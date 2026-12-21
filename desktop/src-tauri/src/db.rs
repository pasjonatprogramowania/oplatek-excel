//! Warstwa SQLite: migracje, kolumny, wiersze, podpisy, szablony, ustawienia.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use base64::Engine;
use chrono::{Local, SecondsFormat, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::models::{
    default_columns, default_template, slugify_label, Block, Column, ColumnType, PageSize, Record,
    SignatureInfo, Table, Template,
};

pub const MAX_LABEL_CHARS: usize = 80;
pub const MAX_TEMPLATE_BLOCKS: usize = 200;
pub const MAX_FORMULA_CHARS: usize = 500;
pub const MAX_TABLE_NAME_CHARS: usize = 80;

/// Data i czas w formacie RFC 3339 (UTC).
pub fn now_iso() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn db_err(err: rusqlite::Error) -> String {
    format!("Błąd bazy danych: {err}")
}

fn validate_cell_value(value: &Value) -> Result<(), String> {
    match value {
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => Ok(()),
        _ => Err("Nieprawidłowa wartość komórki: dozwolone są tekst, liczba, wartość logiczna lub pusta.".into()),
    }
}

fn validate_label(label: &str) -> Result<String, String> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err("Nazwa kolumny nie może być pusta.".into());
    }
    if trimmed.chars().count() > MAX_LABEL_CHARS {
        return Err(format!(
            "Nazwa kolumny może mieć maksymalnie {MAX_LABEL_CHARS} znaków."
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_table_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Nazwa tabeli nie może być pusta.".into());
    }
    if trimmed.chars().count() > MAX_TABLE_NAME_CHARS {
        return Err(format!(
            "Nazwa tabeli może mieć maksymalnie {MAX_TABLE_NAME_CHARS} znaków."
        ));
    }
    Ok(trimmed.to_string())
}
fn validate_formula(formula: Option<String>) -> Result<Option<String>, String> {
    match formula {
        None => Ok(None),
        Some(text) => {
            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                return Ok(None);
            }
            if trimmed.chars().count() > MAX_FORMULA_CHARS {
                return Err(format!(
                    "Formuła może mieć maksymalnie {MAX_FORMULA_CHARS} znaków."
                ));
            }
            Ok(Some(trimmed))
        }
    }
}

fn parse_values(values_json: &str) -> Result<Map<String, Value>, String> {
    let value: Value =
        serde_json::from_str(values_json).map_err(|e| format!("Uszkodzone dane wiersza: {e}"))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => Err("Uszkodzone dane wiersza: oczekiwano obiektu JSON.".into()),
    }
}

/// Dopisuje do wartości wiersza wyniki kolumn typu „formuła” (bez nadpisywania danych źródłowych).
fn apply_formulas(
    columns: &[Column],
    all_rows: &[Map<String, Value>],
    values: &mut Map<String, Value>,
) {
    let formula_columns: Vec<&Column> = columns
        .iter()
        .filter(|column| {
            column.col_type == ColumnType::Formula
                && column
                    .formula
                    .as_deref()
                    .is_some_and(|formula| !formula.trim().is_empty())
        })
        .collect();
    if formula_columns.is_empty() {
        return;
    }
    let row_snapshot = values.clone();
    for column in formula_columns {
        let formula = column.formula.as_deref().unwrap_or_default();
        let ctx = crate::formula::FormulaContext {
            columns,
            row_values: &row_snapshot,
            all_rows,
        };
        match crate::formula::evaluate(formula, &ctx) {
            Ok(Value::Null) => {
                values.remove(&column.id);
            }
            Ok(value) => {
                values.insert(column.id.clone(), value);
            }
            Err(err) => {
                values.insert(column.id.clone(), Value::String(format!("#BŁĄD!: {err}")));
            }
        }
    }
}

fn column_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Column> {
    let col_type_str: String = row.get(3)?;
    let col_type = ColumnType::parse(&col_type_str).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
        )
    })?;
    Ok(Column {
        id: row.get(0)?,
        key: row.get(1)?,
        label: row.get(2)?,
        col_type,
        position: row.get(4)?,
        required: row.get::<_, i64>(5)? != 0,
        formula: row.get(6)?,
        table_id: row.get(7)?,
    })
}

fn template_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Template> {
    let page_size_str: String = row.get(2)?;
    let page_size = match page_size_str.as_str() {
        "a4" => PageSize::A4,
        "a5" => PageSize::A5,
        other => {
            return Err(rusqlite::Error::FromSqlConversionFailure(
                2,
                rusqlite::types::Type::Text,
                Box::new(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("Nieznany rozmiar strony: {other}"),
                )),
            ))
        }
    };
    let blocks_json: String = row.get(3)?;
    let blocks: Vec<Block> = serde_json::from_str(&blocks_json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Uszkodzone bloki szablonu: {e}"),
            )),
        )
    })?;
    let margins_json: Option<String> = row.get(5)?;
    let margins = margins_json
        .as_deref()
        .and_then(|raw| serde_json::from_str(raw).ok())
        .unwrap_or_default();
    Ok(Template {
        id: row.get(0)?,
        name: row.get(1)?,
        page_size,
        blocks,
        margins,
        font_family: row.get(6)?,
        updated_at: row.get(4)?,
    })
}

/// Generuje kryptograficznie losowy token sesji (256 bitów entropii, 64 znaki hex).
fn generate_session_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

/// Katalog danych aplikacji (SQLite). Klonowalny uchwyt do jednego połączenia.
#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        if let Some(parent) = path.as_ref().parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Nie udało się utworzyć katalogu danych: {e}"))?;
            }
        }
        let conn = Connection::open(path).map_err(db_err)?;
        Self::from_conn(conn)
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(db_err)?;
        Self::from_conn(conn)
    }

    fn from_conn(mut conn: Connection) -> Result<Self, String> {
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(db_err)?;
        run_migrations(&mut conn)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.seed()?;
        Ok(db)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn seed(&self) -> Result<(), String> {
        let mut conn = self.lock();
        let seeded: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'seeded_v1'",
                [],
                |r| r.get(0),
            )
            .optional()
            .map_err(db_err)?;
        if seeded.is_some() {
            return Ok(());
        }
        let table_id = Self::active_table_id_conn(&conn)?;
        let tx = conn.transaction().map_err(db_err)?;
        let columns_count: i64 = tx
            .query_row("SELECT COUNT(*) FROM columns", [], |r| r.get(0))
            .map_err(db_err)?;
        if columns_count == 0 {
            for col in default_columns() {
                tx.execute(
                    "INSERT INTO columns (id, \"key\", label, col_type, position, required, formula, table_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![col.id, col.key, col.label, col.col_type.as_str(), col.position, col.required as i64, col.formula, table_id],
                )
                .map_err(db_err)?;
            }
        }
        let templates_count: i64 = tx
            .query_row("SELECT COUNT(*) FROM templates", [], |r| r.get(0))
            .map_err(db_err)?;
        if templates_count == 0 {
            let tpl = default_template();
            let blocks_json =
                serde_json::to_string(&tpl.blocks).map_err(|e| format!("Błąd szablonu: {e}"))?;
            tx.execute(
                "INSERT INTO templates (id, name, page_size, blocks_json, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![tpl.id, tpl.name, "a4", blocks_json, now_iso()],
            )
            .map_err(db_err)?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO settings (key, value) VALUES ('session_token', ?1)",
            params![generate_session_token()],
        )
        .map_err(db_err)?;
        tx.execute(
            "INSERT INTO settings (key, value) VALUES ('seeded_v1', '1')",
            [],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    // ---------- Ustawienia / token ----------

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self.lock();
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(db_err)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn session_token(&self) -> Result<String, String> {
        if let Some(token) = self.get_setting("session_token")? {
            if !token.is_empty() {
                return Ok(token);
            }
        }
        let token = generate_session_token();
        self.set_setting("session_token", &token)?;
        Ok(token)
    }

    // ---------- Tabele (katalogi) ----------

    fn active_table_id_conn(conn: &Connection) -> Result<String, String> {
        if let Some(id) = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'active_table_id'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(db_err)?
        {
            let exists: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM tables WHERE id = ?1)",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(db_err)?;
            if exists {
                return Ok(id);
            }
        }
        conn.query_row(
            "SELECT id FROM tables ORDER BY created_at ASC, rowid ASC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .map_err(db_err)
    }

    fn table_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Table> {
        Ok(Table {
            id: row.get(0)?,
            name: row.get(1)?,
            created_at: row.get(2)?,
            updated_at: row.get(3)?,
        })
    }

    pub fn active_table_id(&self) -> Result<String, String> {
        let conn = self.lock();
        Self::active_table_id_conn(&conn)
    }

    pub fn set_active_table(&self, id: &str) -> Result<(), String> {
        let conn = self.lock();
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tables WHERE id = ?1)",
                params![id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        if !exists {
            return Err("Nie znaleziono tabeli o podanym identyfikatorze.".into());
        }
        conn.execute(
            "INSERT INTO settings (key, value) VALUES ('active_table_id', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![id],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn list_tables(&self) -> Result<Vec<Table>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT id, name, created_at, updated_at FROM tables ORDER BY created_at ASC, rowid ASC")
            .map_err(db_err)?;
        let rows = stmt.query_map([], Self::table_from_row).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn create_table(&self, name: &str) -> Result<Table, String> {
        let name = validate_table_name(name)?;
        let mut conn = self.lock();
        let now = now_iso();
        let table = Table {
            id: Uuid::new_v4().to_string(),
            name,
            created_at: now.clone(),
            updated_at: now,
        };
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute(
            "INSERT INTO tables (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![table.id, table.name, table.created_at, table.updated_at],
        )
        .map_err(db_err)?;
        for (position, col) in default_columns().into_iter().enumerate() {
            tx.execute(
                "INSERT INTO columns (id, \"key\", label, col_type, position, required, formula, table_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![Uuid::new_v4().to_string(), col.key, col.label, col.col_type.as_str(), position as i64, col.required as i64, col.formula, table.id],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)?;
        Ok(table)
    }

    pub fn rename_table(&self, id: &str, name: &str) -> Result<Table, String> {
        let name = validate_table_name(name)?;
        let conn = self.lock();
        let changed = conn
            .execute(
                "UPDATE tables SET name = ?1, updated_at = ?2 WHERE id = ?3",
                params![name, now_iso(), id],
            )
            .map_err(db_err)?;
        if changed == 0 {
            return Err("Nie znaleziono tabeli o podanym identyfikatorze.".into());
        }
        conn.query_row(
            "SELECT id, name, created_at, updated_at FROM tables WHERE id = ?1",
            params![id],
            Self::table_from_row,
        )
        .map_err(db_err)
    }

    pub fn delete_table(&self, id: &str) -> Result<(), String> {
        let mut conn = self.lock();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM tables", [], |r| r.get(0))
            .map_err(db_err)?;
        if count <= 1 {
            return Err("Nie można usunąć jedynej tabeli.".into());
        }
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tables WHERE id = ?1)",
                params![id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        if !exists {
            return Err("Nie znaleziono tabeli o podanym identyfikatorze.".into());
        }
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute("DELETE FROM signatures WHERE record_id IN (SELECT id FROM records WHERE table_id = ?1)", params![id]).map_err(db_err)?;
        tx.execute("DELETE FROM records WHERE table_id = ?1", params![id])
            .map_err(db_err)?;
        tx.execute("DELETE FROM columns WHERE table_id = ?1", params![id])
            .map_err(db_err)?;
        tx.execute("DELETE FROM tables WHERE id = ?1", params![id])
            .map_err(db_err)?;
        tx.execute(
            "DELETE FROM settings WHERE key = 'active_table_id' AND value = ?1",
            params![id],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(())
    }

    // ---------- Kolumny ----------

    pub fn list_columns(&self) -> Result<Vec<Column>, String> {
        let conn = self.lock();
        let table_id = Self::active_table_id_conn(&conn)?;
        Self::load_columns(&conn, &table_id)
    }

    fn load_columns(conn: &Connection, table_id: &str) -> Result<Vec<Column>, String> {
        let mut stmt = conn
            .prepare("SELECT id, \"key\", label, col_type, position, required, formula, table_id FROM columns WHERE table_id = ?1 ORDER BY position ASC, rowid ASC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![table_id], column_from_row)
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn get_column(&self, id: &str) -> Result<Column, String> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, \"key\", label, col_type, position, required, formula, table_id FROM columns WHERE id = ?1",
            params![id],
            column_from_row,
        )
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| "Nie znaleziono kolumny o podanym identyfikatorze.".to_string())
    }

    pub fn add_column(
        &self,
        label: &str,
        col_type: ColumnType,
        required: bool,
        formula: Option<String>,
    ) -> Result<Column, String> {
        let label = validate_label(label)?;
        let formula = validate_formula(formula)?;
        let conn = self.lock();
        let table_id = Self::active_table_id_conn(&conn)?;
        let existing_keys: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT \"key\" FROM columns WHERE table_id = ?1")
                .map_err(db_err)?;
            let rows = stmt
                .query_map(params![table_id], |r| r.get::<_, String>(0))
                .map_err(db_err)?;
            let mut keys = Vec::new();
            for row in rows {
                keys.push(row.map_err(db_err)?);
            }
            keys
        };
        let base = slugify_label(&label);
        let mut key = base.clone();
        let mut suffix = 2;
        while existing_keys.iter().any(|k| k == &key) {
            key = format!("{base}_{suffix}");
            suffix += 1;
        }
        let next_position: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM columns WHERE table_id = ?1",
                params![table_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        let col = Column {
            id: Uuid::new_v4().to_string(),
            key,
            label,
            col_type,
            position: next_position,
            required,
            formula,
            table_id,
        };
        conn.execute(
            "INSERT INTO columns (id, \"key\", label, col_type, position, required, formula, table_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![col.id, col.key, col.label, col.col_type.as_str(), col.position, col.required as i64, col.formula, col.table_id],
        )
        .map_err(db_err)?;
        Ok(col)
    }

    pub fn update_column(
        &self,
        id: &str,
        label: Option<String>,
        col_type: Option<ColumnType>,
        required: Option<bool>,
        formula: Option<String>,
    ) -> Result<Column, String> {
        let mut col = self.get_column(id)?;
        if let Some(label) = label {
            col.label = validate_label(&label)?;
        }
        if let Some(col_type) = col_type {
            col.col_type = col_type;
        }
        if let Some(required) = required {
            col.required = required;
        }
        if let Some(formula) = formula {
            col.formula = validate_formula(Some(formula))?;
        }
        if col.col_type != ColumnType::Formula {
            col.formula = None;
        }
        let conn = self.lock();
        conn.execute(
            "UPDATE columns SET label = ?1, col_type = ?2, required = ?3, formula = ?4 WHERE id = ?5",
            params![
                col.label,
                col.col_type.as_str(),
                col.required as i64,
                col.formula,
                col.id
            ],
        )
        .map_err(db_err)?;
        Ok(col)
    }

    pub fn delete_column(&self, id: &str) -> Result<(), String> {
        let conn = self.lock();
        let changed = conn
            .execute("DELETE FROM columns WHERE id = ?1", params![id])
            .map_err(db_err)?;
        if changed == 0 {
            return Err("Nie znaleziono kolumny o podanym identyfikatorze.".into());
        }
        Ok(())
    }

    pub fn reorder_columns(&self, ids: &[String]) -> Result<Vec<Column>, String> {
        let mut conn = self.lock();
        let table_id = Self::active_table_id_conn(&conn)?;
        let current: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT id FROM columns WHERE table_id = ?1")
                .map_err(db_err)?;
            let rows = stmt
                .query_map(params![table_id], |r| r.get::<_, String>(0))
                .map_err(db_err)?;
            let mut ids = Vec::new();
            for row in rows {
                ids.push(row.map_err(db_err)?);
            }
            ids
        };
        let mut sorted_current = current.clone();
        let mut sorted_new = ids.to_vec();
        sorted_current.sort();
        sorted_new.sort();
        if sorted_current != sorted_new {
            return Err("Lista kolumn nie zgadza się z bieżącym zestawem kolumn.".into());
        }
        let tx = conn.transaction().map_err(db_err)?;
        for (index, id) in ids.iter().enumerate() {
            tx.execute(
                "UPDATE columns SET position = ?1 WHERE id = ?2",
                params![index as i64, id],
            )
            .map_err(db_err)?;
        }
        tx.commit().map_err(db_err)?;
        drop(conn);
        self.list_columns()
    }

    // ---------- Wiersze ----------

    fn load_signatures_for_record(
        conn: &Connection,
        record_id: &str,
    ) -> Result<HashMap<String, SignatureInfo>, String> {
        let mut stmt = conn
            .prepare("SELECT column_id, png_blob, signed_at FROM signatures WHERE record_id = ?1")
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![record_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(db_err)?;
        let engine = base64::engine::general_purpose::STANDARD;
        let mut map = HashMap::new();
        for row in rows {
            let (column_id, blob, signed_at) = row.map_err(db_err)?;
            let data_url = format!("data:image/png;base64,{}", engine.encode(&blob));
            map.insert(
                column_id.clone(),
                SignatureInfo {
                    record_id: record_id.to_string(),
                    column_id,
                    signed_at,
                    data_url,
                },
            );
        }
        Ok(map)
    }

    fn load_record(conn: &Connection, id: &str) -> Result<Record, String> {
        let row = conn
            .query_row(
                "SELECT id, values_json, created_at, updated_at, done FROM records WHERE id = ?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)? != 0,
                    ))
                },
            )
            .optional()
            .map_err(db_err)?
            .ok_or_else(|| "Nie znaleziono wiersza o podanym identyfikatorze.".to_string())?;
        Ok(Record {
            id: row.0,
            values: parse_values(&row.1)?,
            signatures: Self::load_signatures_for_record(conn, id)?,
            done: row.4,
            created_at: row.2,
            updated_at: row.3,
        })
    }

    /// Zwraca wiersz z dowolnej tabeli; formuły liczą się w obrębie tabeli tego wiersza.
    pub fn get_record(&self, id: &str) -> Result<Record, String> {
        let conn = self.lock();
        let mut record = Self::load_record(&conn, id)?;
        let table_id: String = conn
            .query_row(
                "SELECT table_id FROM records WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        let columns = Self::load_columns(&conn, &table_id)?;
        if columns.iter().any(|c| c.col_type == ColumnType::Formula) {
            let all_rows = Self::load_all_values(&conn, &table_id)?;
            apply_formulas(&columns, &all_rows, &mut record.values);
        }
        Ok(record)
    }

    fn load_all_values(
        conn: &Connection,
        table_id: &str,
    ) -> Result<Vec<Map<String, Value>>, String> {
        let mut stmt = conn
            .prepare("SELECT values_json FROM records WHERE table_id = ?1 ORDER BY rowid ASC")
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![table_id], |r| r.get::<_, String>(0))
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(parse_values(&row.map_err(db_err)?)?);
        }
        Ok(out)
    }

    pub fn list_records(&self) -> Result<Vec<Record>, String> {
        let conn = self.lock();
        let table_id = Self::active_table_id_conn(&conn)?;
        let mut signatures: HashMap<String, HashMap<String, SignatureInfo>> = HashMap::new();
        {
            let engine = base64::engine::general_purpose::STANDARD;
            let mut stmt = conn
                .prepare(
                    "SELECT s.record_id, s.column_id, s.png_blob, s.signed_at
                     FROM signatures s JOIN records r ON r.id = s.record_id
                     WHERE r.table_id = ?1",
                )
                .map_err(db_err)?;
            let rows = stmt
                .query_map(params![table_id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Vec<u8>>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })
                .map_err(db_err)?;
            for row in rows {
                let (record_id, column_id, blob, signed_at) = row.map_err(db_err)?;
                let data_url = format!("data:image/png;base64,{}", engine.encode(&blob));
                signatures.entry(record_id.clone()).or_default().insert(
                    column_id.clone(),
                    SignatureInfo {
                        record_id,
                        column_id,
                        signed_at,
                        data_url,
                    },
                );
            }
        }
        let mut stmt = conn
            .prepare(
                "SELECT id, values_json, created_at, updated_at, done FROM records WHERE table_id = ?1 ORDER BY rowid ASC",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![table_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)? != 0,
                ))
            })
            .map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            let (id, values_json, created_at, updated_at, done) = row.map_err(db_err)?;
            let signatures = signatures.remove(&id).unwrap_or_default();
            out.push(Record {
                id,
                values: parse_values(&values_json)?,
                signatures,
                done,
                created_at,
                updated_at,
            });
        }
        drop(stmt);
        let columns = Self::load_columns(&conn, &table_id)?;
        if columns.iter().any(|c| c.col_type == ColumnType::Formula) {
            let all_rows: Vec<Map<String, Value>> =
                out.iter().map(|record| record.values.clone()).collect();
            for record in out.iter_mut() {
                apply_formulas(&columns, &all_rows, &mut record.values);
            }
        }
        Ok(out)
    }

    /// Tworzy wiersz. `apply_defaults` wypełnia kolumny daty dzisiejszą datą (UI); import go wyłącza.
    pub fn create_record(
        &self,
        values: Option<Map<String, Value>>,
        apply_defaults: bool,
    ) -> Result<Record, String> {
        let columns = self.list_columns()?;
        let mut clean = Map::new();
        if let Some(vals) = values {
            for col in &columns {
                if matches!(col.col_type, ColumnType::Signature | ColumnType::Formula) {
                    continue;
                }
                if let Some(value) = vals.get(&col.id) {
                    validate_cell_value(value)?;
                    if !value.is_null() {
                        clean.insert(col.id.clone(), value.clone());
                    }
                }
            }
        }
        if apply_defaults {
            let now = Local::now();
            for col in &columns {
                if clean.contains_key(&col.id) {
                    continue;
                }
                match col.col_type {
                    ColumnType::Date => {
                        clean.insert(
                            col.id.clone(),
                            Value::String(now.format("%Y-%m-%d").to_string()),
                        );
                    }
                    ColumnType::Datetime => {
                        clean.insert(
                            col.id.clone(),
                            Value::String(now.format("%Y-%m-%dT%H:%M").to_string()),
                        );
                    }
                    _ => {}
                }
            }
        }
        let table_id = self.active_table_id()?;
        let id = Uuid::new_v4().to_string();
        let now = now_iso();
        let values_json = serde_json::to_string(&Value::Object(clean))
            .map_err(|e| format!("Błąd zapisu wiersza: {e}"))?;
        let conn = self.lock();
        conn.execute(
            "INSERT INTO records (id, table_id, values_json, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, table_id, values_json, now, now],
        )
        .map_err(db_err)?;
        Self::load_record(&conn, &id)
    }

    pub fn update_record(&self, id: &str, values: Map<String, Value>) -> Result<Record, String> {
        let columns = self.list_columns()?;
        let mut conn = self.lock();
        let existing = Self::load_record(&conn, id)?;
        let mut merged = existing.values;
        for (column_id, value) in values {
            let Some(col) = columns.iter().find(|c| c.id == column_id) else {
                continue;
            };
            if matches!(col.col_type, ColumnType::Signature | ColumnType::Formula) {
                continue;
            }
            validate_cell_value(&value)?;
            if value.is_null() {
                merged.remove(&col.id);
            } else {
                merged.insert(col.id.clone(), value);
            }
        }
        let values_json = serde_json::to_string(&Value::Object(merged))
            .map_err(|e| format!("Błąd zapisu wiersza: {e}"))?;
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute(
            "UPDATE records SET values_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![values_json, now_iso(), id],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        drop(conn);
        self.get_record(id)
    }

    pub fn delete_record(&self, id: &str) -> Result<(), String> {
        let conn = self.lock();
        let changed = conn
            .execute("DELETE FROM records WHERE id = ?1", params![id])
            .map_err(db_err)?;
        if changed == 0 {
            return Err("Nie znaleziono wiersza o podanym identyfikatorze.".into());
        }
        Ok(())
    }

    /// Oznacza wiersz jako ukończony (lub przywraca) bez usuwania go z tabeli.
    pub fn set_record_done(&self, id: &str, done: bool) -> Result<Record, String> {
        let conn = self.lock();
        let changed = conn
            .execute(
                "UPDATE records SET done = ?1, updated_at = ?2 WHERE id = ?3",
                params![done as i64, now_iso(), id],
            )
            .map_err(db_err)?;
        if changed == 0 {
            return Err("Nie znaleziono wiersza o podanym identyfikatorze.".into());
        }
        drop(conn);
        self.get_record(id)
    }

    // ---------- Podpisy ----------

    pub fn save_signature(
        &self,
        record_id: &str,
        column_id: &str,
        png_blob: &[u8],
        signed_at: &str,
    ) -> Result<(), String> {
        let column = self.get_column(column_id)?;
        if column.col_type != ColumnType::Signature {
            return Err("Wybrana kolumna nie jest kolumną podpisu.".into());
        }
        let conn = self.lock();
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM records WHERE id = ?1)",
                params![record_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        if !exists {
            return Err("Nie znaleziono wiersza o podanym identyfikatorze.".into());
        }
        conn.execute(
            "INSERT INTO signatures (id, record_id, column_id, png_blob, signed_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(record_id, column_id) DO UPDATE SET png_blob = excluded.png_blob, signed_at = excluded.signed_at",
            params![Uuid::new_v4().to_string(), record_id, column_id, png_blob, signed_at],
        )
        .map_err(db_err)?;
        Ok(())
    }

    pub fn clear_signature(&self, record_id: &str, column_id: &str) -> Result<bool, String> {
        let conn = self.lock();
        let changed = conn
            .execute(
                "DELETE FROM signatures WHERE record_id = ?1 AND column_id = ?2",
                params![record_id, column_id],
            )
            .map_err(db_err)?;
        Ok(changed > 0)
    }

    /// Czyści podpisy wyłącznie w aktywnej tabeli.
    pub fn clear_all_signatures(&self) -> Result<usize, String> {
        let conn = self.lock();
        let table_id = Self::active_table_id_conn(&conn)?;
        let changed = conn
            .execute(
                "DELETE FROM signatures WHERE record_id IN (SELECT id FROM records WHERE table_id = ?1)",
                params![table_id],
            )
            .map_err(db_err)?;
        Ok(changed)
    }

    /// Surowa mapa podpisów wiersza: column_id -> (png, signed_at).
    pub fn signature_blobs(
        &self,
        record_id: &str,
    ) -> Result<HashMap<String, (Vec<u8>, String)>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT column_id, png_blob, signed_at FROM signatures WHERE record_id = ?1")
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![record_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(db_err)?;
        let mut map = HashMap::new();
        for row in rows {
            let (column_id, blob, signed_at) = row.map_err(db_err)?;
            map.insert(column_id, (blob, signed_at));
        }
        Ok(map)
    }

    pub fn signature_blob(
        &self,
        record_id: &str,
        column_id: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let conn = self.lock();
        conn.query_row(
            "SELECT png_blob FROM signatures WHERE record_id = ?1 AND column_id = ?2",
            params![record_id, column_id],
            |r| r.get::<_, Vec<u8>>(0),
        )
        .optional()
        .map_err(db_err)
    }

    // ---------- Szablony ----------

    pub fn list_templates(&self) -> Result<Vec<Template>, String> {
        let conn = self.lock();
        let mut stmt = conn
            .prepare("SELECT id, name, page_size, blocks_json, updated_at, margins_json, font_family FROM templates ORDER BY rowid ASC")
            .map_err(db_err)?;
        let rows = stmt.query_map([], template_from_row).map_err(db_err)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(db_err)?);
        }
        Ok(out)
    }

    pub fn get_template(&self, id: &str) -> Result<Template, String> {
        let conn = self.lock();
        conn.query_row(
            "SELECT id, name, page_size, blocks_json, updated_at, margins_json, font_family FROM templates WHERE id = ?1",
            params![id],
            template_from_row,
        )
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| "Nie znaleziono szablonu dokumentu.".to_string())
    }

    pub fn save_template(&self, mut template: Template) -> Result<Template, String> {
        let name = template.name.trim().to_string();
        if name.is_empty() {
            return Err("Nazwa szablonu nie może być pusta.".into());
        }
        if name.chars().count() > 120 {
            return Err("Nazwa szablonu może mieć maksymalnie 120 znaków.".into());
        }
        if template.blocks.len() > MAX_TEMPLATE_BLOCKS {
            return Err(format!(
                "Szablon może zawierać maksymalnie {MAX_TEMPLATE_BLOCKS} bloków."
            ));
        }
        template.name = name;
        if template.id.trim().is_empty() {
            template.id = Uuid::new_v4().to_string();
        }
        template.updated_at = now_iso();
        let page_size = match template.page_size {
            PageSize::A4 => "a4",
            PageSize::A5 => "a5",
        };
        let blocks_json = serde_json::to_string(&template.blocks)
            .map_err(|e| format!("Błąd zapisu szablonu: {e}"))?;
        let margins_json = serde_json::to_string(&template.margins)
            .map_err(|e| format!("Błąd zapisu marginesów szablonu: {e}"))?;
        let conn = self.lock();
        conn.execute(
            "INSERT INTO templates (id, name, page_size, blocks_json, updated_at, margins_json, font_family) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name, page_size = excluded.page_size, blocks_json = excluded.blocks_json, updated_at = excluded.updated_at, margins_json = excluded.margins_json, font_family = excluded.font_family",
            params![template.id, template.name, page_size, blocks_json, template.updated_at, margins_json, template.font_family],
        )
        .map_err(db_err)?;
        Ok(template)
    }

    pub fn delete_template(&self, id: &str) -> Result<(), String> {
        let conn = self.lock();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM templates", [], |r| r.get(0))
            .map_err(db_err)?;
        if count <= 1 {
            return Err("Nie można usunąć jedynego szablonu.".into());
        }
        let changed = conn
            .execute("DELETE FROM templates WHERE id = ?1", params![id])
            .map_err(db_err)?;
        if changed == 0 {
            return Err("Nie znaleziono szablonu dokumentu.".into());
        }
        Ok(())
    }
}

fn run_migrations(conn: &mut Connection) -> Result<(), String> {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(db_err)?;
    if version < 1 {
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS columns (
                id TEXT PRIMARY KEY,
                \"key\" TEXT NOT NULL UNIQUE,
                label TEXT NOT NULL,
                col_type TEXT NOT NULL,
                position INTEGER NOT NULL,
                required INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS records (
                id TEXT PRIMARY KEY,
                values_json TEXT NOT NULL DEFAULT '{}',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS signatures (
                id TEXT PRIMARY KEY,
                record_id TEXT NOT NULL REFERENCES records(id) ON DELETE CASCADE,
                column_id TEXT NOT NULL REFERENCES columns(id) ON DELETE CASCADE,
                png_blob BLOB NOT NULL,
                signed_at TEXT NOT NULL,
                UNIQUE(record_id, column_id)
            );
            CREATE TABLE IF NOT EXISTS templates (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                page_size TEXT NOT NULL,
                blocks_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            PRAGMA user_version = 1;",
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
    }
    if version < 2 {
        // v2: formuły kolumn (arkuszowe funkcje obliczane w backendzie).
        let tx = conn.transaction().map_err(db_err)?;
        // Idempotentnie: poprzedni proces mógł dodać kolumnę i przerwać przed zapisem wersji.
        let has_formula = {
            let mut stmt = tx.prepare("PRAGMA table_info(columns)").map_err(db_err)?;
            let names = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(db_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_err)?;
            names.iter().any(|name| name == "formula")
        };
        if !has_formula {
            tx.execute_batch("ALTER TABLE columns ADD COLUMN formula TEXT;")
                .map_err(db_err)?;
        }
        tx.execute_batch("PRAGMA user_version = 2;")
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
    }
    if version < 3 {
        // v3: wiele tabel (katalogów) - tables, table_id w records i columns.
        conn.execute_batch("PRAGMA foreign_keys = OFF;")
            .map_err(db_err)?;
        conn.execute_batch(
            "BEGIN;
             CREATE TABLE IF NOT EXISTS tables (
                 id TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 created_at TEXT NOT NULL,
                 updated_at TEXT NOT NULL
             );
             INSERT INTO tables (id, name, created_at, updated_at)
                 SELECT 'default', 'Opłatek', datetime('now'), datetime('now')
                 WHERE NOT EXISTS (SELECT 1 FROM tables);
             ALTER TABLE records ADD COLUMN table_id TEXT NOT NULL DEFAULT 'default';
             CREATE TABLE columns_v3 (
                 id TEXT PRIMARY KEY,
                 \"key\" TEXT NOT NULL,
                 label TEXT NOT NULL,
                 col_type TEXT NOT NULL,
                 position INTEGER NOT NULL,
                 required INTEGER NOT NULL DEFAULT 0,
                 formula TEXT,
                 table_id TEXT NOT NULL DEFAULT 'default',
                 UNIQUE(table_id, \"key\")
             );
             INSERT INTO columns_v3 (id, \"key\", label, col_type, position, required, formula, table_id)
                 SELECT id, \"key\", label, col_type, position, required, formula, 'default' FROM columns;
             DROP TABLE columns;
             ALTER TABLE columns_v3 RENAME TO columns;
             CREATE INDEX IF NOT EXISTS idx_columns_table ON columns(table_id);
             CREATE INDEX IF NOT EXISTS idx_records_table ON records(table_id);
             PRAGMA user_version = 3;
             COMMIT;",
        )
        .map_err(db_err)?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(db_err)?;
    }
    if version < 4 {
        // v4: marginesy strony dokumentu (JSON w templates).
        let tx = conn.transaction().map_err(db_err)?;
        // Idempotentnie: poprzedni proces mógł dodać kolumnę i przerwać przed zapisem wersji.
        let has_margins = {
            let mut stmt = tx.prepare("PRAGMA table_info(templates)").map_err(db_err)?;
            let names = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(db_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_err)?;
            names.iter().any(|name| name == "margins_json")
        };
        if !has_margins {
            tx.execute_batch("ALTER TABLE templates ADD COLUMN margins_json TEXT;")
                .map_err(db_err)?;
        }
        tx.execute_batch("PRAGMA user_version = 4;")
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
    }
    if version < 5 {
        // v5: rodzina czcionki dokumentu (templates.font_family).
        let tx = conn.transaction().map_err(db_err)?;
        // Idempotentnie: poprzedni proces mógł dodać kolumnę i przerwać przed zapisem wersji.
        let has_font_family = {
            let mut stmt = tx.prepare("PRAGMA table_info(templates)").map_err(db_err)?;
            let names = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(db_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_err)?;
            names.iter().any(|name| name == "font_family")
        };
        if !has_font_family {
            tx.execute_batch("ALTER TABLE templates ADD COLUMN font_family TEXT;")
                .map_err(db_err)?;
        }
        tx.execute_batch("PRAGMA user_version = 5;")
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
    }
    if version < 6 {
        // v6: flaga ukończenia wiersza (records.done) - wiersz zostaje w tabeli.
        let tx = conn.transaction().map_err(db_err)?;
        // Idempotentnie: poprzedni proces mógł dodać kolumnę i przerwać przed zapisem wersji.
        let has_done = {
            let mut stmt = tx.prepare("PRAGMA table_info(records)").map_err(db_err)?;
            let names = stmt
                .query_map([], |row| row.get::<_, String>(1))
                .map_err(db_err)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(db_err)?;
            names.iter().any(|name| name == "done")
        };
        if !has_done {
            tx.execute_batch("ALTER TABLE records ADD COLUMN done INTEGER NOT NULL DEFAULT 0;")
                .map_err(db_err)?;
        }
        tx.execute_batch("PRAGMA user_version = 6;")
            .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_png() -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, 2, 2);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[255u8; 16]).unwrap();
        }
        out
    }

    #[test]
    fn migrations_and_default_columns_seeded() {
        let db = Db::open_in_memory().unwrap();
        let cols = db.list_columns().unwrap();
        let labels: Vec<&str> = cols.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, vec!["Imię", "Nazwisko", "Ile", "Kiedy", "Podpis"]);
        let types: Vec<ColumnType> = cols.iter().map(|c| c.col_type).collect();
        assert_eq!(
            types,
            vec![
                ColumnType::Text,
                ColumnType::Text,
                ColumnType::Number,
                ColumnType::Date,
                ColumnType::Signature
            ]
        );
        let tpls = db.list_templates().unwrap();
        assert_eq!(tpls.len(), 1);
        assert_eq!(tpls[0].name, "Potwierdzenie wydania opłatka");
        assert!(!db.session_token().unwrap().is_empty());
        assert_eq!(db.session_token().unwrap().len(), 64);
    }

    #[test]
    fn dynamic_columns_keep_stable_key_and_id() {
        let db = Db::open_in_memory().unwrap();
        let col = db
            .add_column("Żółć Gęślą", ColumnType::Text, true, None)
            .unwrap();
        assert_eq!(col.key, "zolc_gesla");
        let renamed = db
            .update_column(&col.id, Some("Nowa nazwa".into()), None, None, None)
            .unwrap();
        assert_eq!(renamed.id, col.id);
        assert_eq!(renamed.key, "zolc_gesla");
        assert_eq!(renamed.label, "Nowa nazwa");
        // kolizja klucza
        let col2 = db
            .add_column("Nowa nazwa", ColumnType::Number, false, None)
            .unwrap();
        assert_eq!(col2.key, "nowa_nazwa");
        assert_ne!(col2.key, renamed.key);
        // reorder
        let mut ids: Vec<String> = db
            .list_columns()
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        ids.reverse();
        let reordered = db.reorder_columns(&ids).unwrap();
        assert_eq!(reordered.first().unwrap().id, ids[0]);
        assert!(db.reorder_columns(&["nieistnieje".into()]).is_err());
        // delete
        db.delete_column(&col2.id).unwrap();
        assert!(db.get_column(&col2.id).is_err());
    }

    #[test]
    fn record_signature_roundtrip_and_manual_clear() {
        let db = Db::open_in_memory().unwrap();
        let mut values = Map::new();
        values.insert("imie".into(), json!("Jan"));
        values.insert("nazwisko".into(), json!("Kowalski"));
        values.insert("ile".into(), json!(2));
        let rec = db.create_record(Some(values), true).unwrap();
        assert_eq!(rec.values.get("imie"), Some(&json!("Jan")));
        assert!(rec.values.get("kiedy").unwrap().as_str().unwrap().len() == 10);
        assert_eq!(rec.values.get("podpis"), None);

        let png = sample_png();
        db.save_signature(&rec.id, "podpis", &png, "2026-12-19T14:30:00Z")
            .unwrap();
        let loaded = db.get_record(&rec.id).unwrap();
        assert!(loaded
            .signatures
            .get("podpis")
            .unwrap()
            .data_url
            .starts_with("data:image/png;base64,"));
        assert_eq!(
            loaded.signatures["podpis"].signed_at,
            "2026-12-19T14:30:00Z"
        );
        assert_eq!(db.signature_blob(&rec.id, "podpis").unwrap().unwrap(), png);

        // aktualizacja podpisu nadpisuje, nie duplikuje
        db.save_signature(&rec.id, "podpis", &png, "2026-12-19T15:00:00Z")
            .unwrap();
        assert_eq!(
            db.get_record(&rec.id).unwrap().signatures["podpis"].signed_at,
            "2026-12-19T15:00:00Z"
        );

        // ręczne czyszczenie
        assert!(db.clear_signature(&rec.id, "podpis").unwrap());
        assert!(db.get_record(&rec.id).unwrap().signatures.is_empty());

        // usunięcie wiersza kaskaduje podpis
        db.save_signature(&rec.id, "podpis", &png, "2026-12-19T15:00:00Z")
            .unwrap();
        db.delete_record(&rec.id).unwrap();
        assert!(db.signature_blob(&rec.id, "podpis").unwrap().is_none());
        assert!(db.get_record(&rec.id).is_err());

        // nie można zapisać podpisu w kolumnie tekstowej
        let rec2 = db.create_record(None, false).unwrap();
        assert!(db
            .save_signature(&rec2.id, "imie", &png, "2026-12-19T15:00:00Z")
            .is_err());
    }

    #[test]
    fn clear_all_signatures_and_foreign_key_on_column_delete() {
        let db = Db::open_in_memory().unwrap();
        let r1 = db.create_record(None, false).unwrap();
        let r2 = db.create_record(None, false).unwrap();
        let png = sample_png();
        db.save_signature(&r1.id, "podpis", &png, "2026-12-19T14:30:00Z")
            .unwrap();
        db.save_signature(&r2.id, "podpis", &png, "2026-12-19T14:31:00Z")
            .unwrap();
        assert_eq!(db.clear_all_signatures().unwrap(), 2);
        assert!(db.signature_blobs(&r1.id).unwrap().is_empty());

        let extra = db
            .add_column("Podpis 2", ColumnType::Signature, false, None)
            .unwrap();
        db.save_signature(&r1.id, &extra.id, &png, "2026-12-19T14:30:00Z")
            .unwrap();
        db.delete_column(&extra.id).unwrap();
        assert!(db.signature_blob(&r1.id, &extra.id).unwrap().is_none());
    }

    #[test]
    fn templates_crud_and_last_template_protection() {
        let db = Db::open_in_memory().unwrap();
        let tpls = db.list_templates().unwrap();
        assert_eq!(tpls.len(), 1);
        assert!(db.delete_template(&tpls[0].id).is_err());

        let mut t = tpls[0].clone();
        t.id = String::new();
        t.name = "  Nowy szablon  ".into();
        t.page_size = PageSize::A5;
        t.blocks = vec![Block::Spacer {
            id: "s1".into(),
            height_mm: 12.0,
        }];
        t.margins.top_mm = 5.0;
        t.margins.left_mm = 9.0;
        let saved = db.save_template(t).unwrap();
        assert!(!saved.id.is_empty());
        assert_eq!(saved.name, "Nowy szablon");
        assert_eq!(db.list_templates().unwrap().len(), 2);
        let fetched = db.get_template(&saved.id).unwrap();
        assert_eq!(fetched.page_size, PageSize::A5);
        assert_eq!(fetched.blocks, saved.blocks);
        assert_eq!(fetched.margins, saved.margins);
        assert_eq!(fetched.margins.top_mm, 5.0);
        assert_eq!(fetched.margins.left_mm, 9.0);
        db.delete_template(&saved.id).unwrap();
        assert_eq!(db.list_templates().unwrap().len(), 1);

        let mut bad = tpls[0].clone();
        bad.name = "   ".into();
        assert!(db.save_template(bad).is_err());
    }

    #[test]
    fn record_update_filters_unknown_and_null_removes() {
        let db = Db::open_in_memory().unwrap();
        let rec = db.create_record(None, false).unwrap();
        let mut patch = Map::new();
        patch.insert("imie".into(), json!("Żaneta"));
        patch.insert("nieznana".into(), json!("x"));
        patch.insert("podpis".into(), json!("x"));
        let updated = db.update_record(&rec.id, patch.clone()).unwrap();
        assert_eq!(updated.values.get("imie"), Some(&json!("Żaneta")));
        assert_eq!(updated.values.get("nieznana"), None);
        assert_eq!(updated.values.get("podpis"), None);

        let mut clear = Map::new();
        clear.insert("imie".into(), Value::Null);
        let cleared = db.update_record(&rec.id, clear).unwrap();
        assert_eq!(cleared.values.get("imie"), None);

        let mut invalid = Map::new();
        invalid.insert("imie".into(), json!({"x": 1}));
        assert!(db.update_record(&rec.id, invalid).is_err());
    }

    #[test]
    fn formula_columns_are_computed_like_spreadsheet() {
        let db = Db::open_in_memory().unwrap();
        let r1 = db
            .create_record(
                Some([("ile".to_string(), json!(2))].into_iter().collect()),
                false,
            )
            .unwrap();
        db.create_record(
            Some([("ile".to_string(), json!(3))].into_iter().collect()),
            false,
        )
        .unwrap();

        let doubler = db
            .add_column(
                "Podwójna ilość",
                ColumnType::Formula,
                false,
                Some("{{ile}} * 2".into()),
            )
            .unwrap();
        assert_eq!(doubler.formula.as_deref(), Some("{{ile}} * 2"));
        let records = db.list_records().unwrap();
        assert_eq!(records[0].values.get(&doubler.id), Some(&json!(4)));
        assert_eq!(records[1].values.get(&doubler.id), Some(&json!(6)));

        // Agregaty po wszystkich wierszach (także dla pojedynczego wiersza).
        let suma = db
            .add_column(
                "Suma",
                ColumnType::Formula,
                false,
                Some("SUM({{ile}})".into()),
            )
            .unwrap();
        assert_eq!(
            db.list_records().unwrap()[0].values.get(&suma.id),
            Some(&json!(5))
        );
        assert_eq!(
            db.get_record(&r1.id).unwrap().values.get(&suma.id),
            Some(&json!(5))
        );

        // Błędna formuła nie wywraca aplikacji: pokazuje #BŁĄD!.
        let bad = db
            .add_column(
                "Błąd",
                ColumnType::Formula,
                false,
                Some("NIEZNANA(1)".into()),
            )
            .unwrap();
        let value = db.list_records().unwrap()[0]
            .values
            .get(&bad.id)
            .cloned()
            .unwrap();
        assert!(value.as_str().unwrap().starts_with("#BŁĄD!"));

        // Zmiana wartości źródłowej natychmiast przelicza formułę.
        db.update_record(
            &r1.id,
            [("ile".to_string(), json!(10))].into_iter().collect(),
        )
        .unwrap();
        assert_eq!(
            db.list_records().unwrap()[0].values.get(&doubler.id),
            Some(&json!(20))
        );

        // Formuły są tylko do odczytu (nie da się nadpisać wartości).
        let mut patch = Map::new();
        patch.insert(doubler.id.clone(), json!(999));
        let updated = db.update_record(&r1.id, patch).unwrap();
        assert_ne!(updated.values.get(&doubler.id), Some(&json!(999)));

        // Zmiana typu kolumny na nie-formułę czyści formułę.
        let changed = db
            .update_column(&doubler.id, None, Some(ColumnType::Text), None, None)
            .unwrap();
        assert_eq!(changed.formula, None);
        assert!(db.list_records().unwrap()[0]
            .values
            .get(&doubler.id)
            .is_none());
    }
    #[test]
    fn multiple_tables_crud_and_default_columns() {
        let db = Db::open_in_memory().unwrap();
        let default_id = db.active_table_id().unwrap();
        assert_eq!(db.list_tables().unwrap().len(), 1);
        let second = db.create_table("Wydanie 2").unwrap();
        assert_eq!(second.name, "Wydanie 2");
        assert_eq!(db.list_tables().unwrap().len(), 2);
        // Lista kolumn jest zakresowana do aktywnej tabeli.
        let columns = db.list_columns().unwrap();
        assert!(columns.iter().all(|c| c.table_id == default_id));
        db.set_active_table(&second.id).unwrap();
        assert_eq!(db.active_table_id().unwrap(), second.id);
        let columns = db.list_columns().unwrap();
        assert!(!columns.is_empty());
        assert!(columns.iter().all(|c| c.table_id == second.id));
        let renamed = db.rename_table(&second.id, "  Nowa nazwa  ").unwrap();
        assert_eq!(renamed.name, "Nowa nazwa");
        assert!(db.rename_table(&second.id, "   ").is_err());
        assert!(db.set_active_table("nieistnieje").is_err());
        db.set_active_table(&default_id).unwrap();
        db.delete_table(&second.id).unwrap();
        assert!(db.delete_table(&default_id).is_err());
    }

    #[test]
    fn tables_isolate_columns_records_signatures_and_formulas() {
        let db = Db::open_in_memory().unwrap();
        let first_id = db.active_table_id().unwrap();
        let second = db.create_table("Drugi katalog").unwrap();

        // Wiersz w pierwszej tabeli.
        let first_rec = db
            .create_record(
                Some([("ile".to_string(), json!(2))].into_iter().collect()),
                false,
            )
            .unwrap();

        // Wiersz w drugiej tabeli (kolumny mają nowe identyfikatory, wspólny klucz „ile").
        db.set_active_table(&second.id).unwrap();
        let second_ile = db
            .list_columns()
            .unwrap()
            .into_iter()
            .find(|c| c.key == "ile")
            .unwrap()
            .id;
        let second_rec = db
            .create_record(Some([(second_ile, json!(3))].into_iter().collect()), false)
            .unwrap();

        // Kolumny i wiersze nie przeciekają między tabelami.
        let second_columns = db.list_columns().unwrap();
        assert!(second_columns.iter().all(|c| c.table_id == second.id));
        let second_records = db.list_records().unwrap();
        assert_eq!(second_records.len(), 1);
        assert_eq!(second_records[0].id, second_rec.id);

        db.set_active_table(&first_id).unwrap();
        let first_columns = db.list_columns().unwrap();
        assert!(first_columns.iter().all(|c| c.table_id == first_id));
        let first_records = db.list_records().unwrap();
        assert_eq!(first_records.len(), 1);
        assert_eq!(first_records[0].id, first_rec.id);

        // Formuła SUM liczy tylko wiersze swojej tabeli.
        let first_sum = db
            .add_column(
                "Suma",
                ColumnType::Formula,
                false,
                Some("SUM({{ile}})".into()),
            )
            .unwrap();
        db.set_active_table(&second.id).unwrap();
        let second_sum = db
            .add_column(
                "Suma",
                ColumnType::Formula,
                false,
                Some("SUM({{ile}})".into()),
            )
            .unwrap();
        assert_eq!(second_sum.position, 5);
        assert_eq!(
            db.list_records().unwrap()[0].values.get(&second_sum.id),
            Some(&json!(3))
        );
        // get_record działa dla wiersza z nieaktywnej tabeli i liczy w obrębie jego tabeli.
        db.set_active_table(&first_id).unwrap();
        assert_eq!(first_sum.position, 5);
        let other = db.get_record(&second_rec.id).unwrap();
        assert_eq!(other.values.get(&second_sum.id), Some(&json!(3)));
        assert_eq!(other.values.get(&first_sum.id), None);
        assert_eq!(
            db.list_records().unwrap()[0].values.get(&first_sum.id),
            Some(&json!(2))
        );

        // Zmiana kolejności kolumn działa tylko w obrębie aktywnej tabeli.
        let first_column_ids: Vec<String> = db
            .list_columns()
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        db.set_active_table(&second.id).unwrap();
        assert!(db.reorder_columns(&first_column_ids).is_err());

        // Podpisy są przypisane do wierszy swojej tabeli.
        let first_sig_col = db
            .list_columns()
            .unwrap()
            .into_iter()
            .find(|c| c.col_type == ColumnType::Signature)
            .unwrap();
        db.save_signature(
            &first_rec.id,
            &first_sig_col.id,
            &sample_png(),
            "2026-12-19T14:30:00Z",
        )
        .unwrap();
        db.set_active_table(&second.id).unwrap();
        let second_sig_col = db
            .list_columns()
            .unwrap()
            .into_iter()
            .find(|c| c.col_type == ColumnType::Signature)
            .unwrap();
        db.save_signature(
            &second_rec.id,
            &second_sig_col.id,
            &sample_png(),
            "2026-12-19T14:31:00Z",
        )
        .unwrap();
        assert!(db.list_records().unwrap()[0]
            .signatures
            .contains_key(&second_sig_col.id));
        // Czyszczenie podpisów obejmuje tylko aktywną tabelę.
        assert_eq!(db.clear_all_signatures().unwrap(), 1);
        assert!(db.get_record(&second_rec.id).unwrap().signatures.is_empty());
        assert!(!db.get_record(&first_rec.id).unwrap().signatures.is_empty());
    }
    #[test]
    fn migration_v2_to_v3_keeps_existing_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stara.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE columns (
                    id TEXT PRIMARY KEY,
                    \"key\" TEXT NOT NULL UNIQUE,
                    label TEXT NOT NULL,
                    col_type TEXT NOT NULL,
                    position INTEGER NOT NULL,
                    required INTEGER NOT NULL DEFAULT 0,
                    formula TEXT
                );
                CREATE TABLE records (
                    id TEXT PRIMARY KEY,
                    values_json TEXT NOT NULL DEFAULT '{}',
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE signatures (
                    id TEXT PRIMARY KEY,
                    record_id TEXT NOT NULL REFERENCES records(id) ON DELETE CASCADE,
                    column_id TEXT NOT NULL REFERENCES columns(id) ON DELETE CASCADE,
                    png_blob BLOB NOT NULL,
                    signed_at TEXT NOT NULL,
                    UNIQUE(record_id, column_id)
                );
                CREATE TABLE templates (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    page_size TEXT NOT NULL,
                    blocks_json TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                INSERT INTO columns VALUES ('stara-1', 'imie', 'Imię', 'text', 0, 0, NULL);
                INSERT INTO records VALUES ('stary-wiersz', '{\"imie\":\"Żaneta\"}', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z');
                INSERT INTO templates VALUES ('t1', 'Stary szablon', 'a4', '[]', '2026-12-01T10:00:00Z');
                INSERT INTO settings VALUES ('session_token', 'stary-token');
                PRAGMA user_version = 2;",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let tables = db.list_tables().unwrap();
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].id, "default");
        assert_eq!(db.active_table_id().unwrap(), "default");
        assert_eq!(db.session_token().unwrap(), "stary-token");
        let columns = db.list_columns().unwrap();
        assert_eq!(columns.len(), 1);
        assert_eq!(columns[0].key, "imie");
        assert_eq!(columns[0].table_id, "default");
        let records = db.list_records().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].values.get("imie"), Some(&json!("Żaneta")));
        assert_eq!(db.list_templates().unwrap()[0].name, "Stary szablon");
    }

    #[test]
    fn migration_v5_adds_font_family_without_losing_templates() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v4.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE tables (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE columns (
                    id TEXT PRIMARY KEY,
                    \"key\" TEXT NOT NULL,
                    label TEXT NOT NULL,
                    col_type TEXT NOT NULL,
                    position INTEGER NOT NULL,
                    required INTEGER NOT NULL DEFAULT 0,
                    formula TEXT,
                    table_id TEXT NOT NULL DEFAULT 'default',
                    UNIQUE(table_id, \"key\")
                );
                CREATE TABLE records (
                    id TEXT PRIMARY KEY,
                    values_json TEXT NOT NULL DEFAULT '{}',
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    table_id TEXT NOT NULL DEFAULT 'default'
                );
                CREATE TABLE signatures (
                    id TEXT PRIMARY KEY,
                    record_id TEXT NOT NULL REFERENCES records(id) ON DELETE CASCADE,
                    column_id TEXT NOT NULL REFERENCES columns(id) ON DELETE CASCADE,
                    png_blob BLOB NOT NULL,
                    signed_at TEXT NOT NULL,
                    UNIQUE(record_id, column_id)
                );
                CREATE TABLE templates (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    page_size TEXT NOT NULL,
                    blocks_json TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    margins_json TEXT
                );
                CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                INSERT INTO tables VALUES ('default', 'Opłatek', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z');
                INSERT INTO templates VALUES ('t1', 'Stary szablon', 'a4', '[]', '2026-12-01T10:00:00Z', '{\"topMm\":10,\"bottomMm\":10,\"leftMm\":10,\"rightMm\":10}');
                INSERT INTO settings VALUES ('session_token', 'stary-token');
                PRAGMA user_version = 4;",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let templates = db.list_templates().unwrap();
        assert_eq!(templates.len(), 1);
        assert_eq!(templates[0].name, "Stary szablon");
        assert_eq!(templates[0].margins.top_mm, 10.0);
        assert_eq!(templates[0].font_family, None);
        // Zapis i odczyt wybranej czcionki w tej samej bazie.
        let mut template = templates[0].clone();
        template.font_family = Some("Lato".into());
        db.save_template(template).unwrap();
        assert_eq!(
            db.list_templates().unwrap()[0].font_family.as_deref(),
            Some("Lato")
        );
    }

    #[test]
    fn migration_v6_adds_done_without_losing_records() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v5.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE tables (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL
                );
                CREATE TABLE columns (
                    id TEXT PRIMARY KEY,
                    \"key\" TEXT NOT NULL,
                    label TEXT NOT NULL,
                    col_type TEXT NOT NULL,
                    position INTEGER NOT NULL,
                    required INTEGER NOT NULL DEFAULT 0,
                    formula TEXT,
                    table_id TEXT NOT NULL DEFAULT 'default',
                    UNIQUE(table_id, \"key\")
                );
                CREATE TABLE records (
                    id TEXT PRIMARY KEY,
                    values_json TEXT NOT NULL DEFAULT '{}',
                    created_at TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    table_id TEXT NOT NULL DEFAULT 'default'
                );
                CREATE TABLE signatures (
                    id TEXT PRIMARY KEY,
                    record_id TEXT NOT NULL REFERENCES records(id) ON DELETE CASCADE,
                    column_id TEXT NOT NULL REFERENCES columns(id) ON DELETE CASCADE,
                    png_blob BLOB NOT NULL,
                    signed_at TEXT NOT NULL,
                    UNIQUE(record_id, column_id)
                );
                CREATE TABLE templates (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    page_size TEXT NOT NULL,
                    blocks_json TEXT NOT NULL,
                    updated_at TEXT NOT NULL,
                    margins_json TEXT,
                    font_family TEXT
                );
                CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                INSERT INTO tables VALUES ('default', 'Opłatek', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z');
                INSERT INTO records VALUES ('stary-wiersz', '{\"imie\":\"Żaneta\"}', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z', 'default');
                PRAGMA user_version = 5;",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let records = db.list_records().unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].values.get("imie"), Some(&json!("Żaneta")));
        assert!(!records[0].done);
        assert!(!db.get_record("stary-wiersz").unwrap().done);
        // Flaga przeżywa ponowne otwarcie bazy (dane w SQLite).
        db.set_record_done("stary-wiersz", true).unwrap();
        drop(db);
        let db = Db::open(&path).unwrap();
        assert!(db.get_record("stary-wiersz").unwrap().done);
        let records = db.list_records().unwrap();
        assert_eq!(records.len(), 1);
        assert!(records[0].done);
    }

    #[test]
    fn set_record_done_toggles_flag_and_keeps_record_listed() {
        let db = Db::open_in_memory().unwrap();
        let rec = db.create_record(None, false).unwrap();
        assert!(!rec.done);
        assert!(!db.list_records().unwrap()[0].done);

        let done = db.set_record_done(&rec.id, true).unwrap();
        assert_eq!(done.id, rec.id);
        assert!(done.done);
        assert!(db.get_record(&rec.id).unwrap().done);
        let records = db.list_records().unwrap();
        assert_eq!(records.len(), 1, "ukończony wiersz nadal jest na liście");
        assert!(records[0].done);

        let restored = db.set_record_done(&rec.id, false).unwrap();
        assert!(!restored.done);
        assert!(!db.get_record(&rec.id).unwrap().done);
        assert_eq!(db.list_records().unwrap().len(), 1);
        assert!(!db.list_records().unwrap()[0].done);

        assert!(db.set_record_done("nieistnieje", true).is_err());
    }
}
