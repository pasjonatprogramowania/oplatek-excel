//! Import i eksport danych tabeli do plików .xlsx / .csv (calamine, rust_xlsxwriter, csv).

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

use calamine::{open_workbook_auto, Data, Reader};
use chrono::{DateTime, Duration, Local, NaiveDate, NaiveTime};
use rust_xlsxwriter::{Format, Image, Workbook};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::db::Db;
use crate::models::{display_value, Column, ColumnType};

/// Podsumowanie eksportu.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExportSummary {
    pub path: String,
    pub rows: usize,
    pub columns: usize,
    pub embedded_signatures: usize,
}

/// Docelowe kolumny podczas importu.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum ImportTarget {
    Existing { column_id: String },
    New { label: String, col_type: ColumnType },
    Skip,
}

/// Mapowanie jednej kolumny pliku.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ColumnMapping {
    pub file_column: String,
    pub target: ImportTarget,
}

/// Podgląd importu (kreator mapowania kolumn).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub file_columns: Vec<String>,
    /// Sugerowane istniejące kolumny (id) dopasowane po etykiecie lub kluczu.
    pub suggested_mapping: Vec<Option<String>>,
    pub rows_count: usize,
    pub sample_rows: Vec<Vec<String>>,
}

/// Podsumowanie importu.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub imported_rows: usize,
    pub created_columns: usize,
    pub skipped_columns: usize,
}

fn normalize_header(value: &str) -> String {
    value
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'ą' => 'a',
            'ć' => 'c',
            'ę' => 'e',
            'ł' => 'l',
            'ń' => 'n',
            'ó' => 'o',
            'ś' => 's',
            'ź' | 'ż' => 'z',
            ' ' | '-' | '.' | '/' => '_',
            other => other,
        })
        .collect()
}

/// Konwertuje numer seryjny daty Excela na ISO (data lub data i czas).
fn excel_datetime_to_string(serial: f64) -> Option<String> {
    if !serial.is_finite() || serial < 0.0 {
        return None;
    }
    // Excel liczy dni od 1899-12-30, ale dla wartości < 60 błędnie traktuje 1900 jako przestępny.
    let serial = if serial < 60.0 { serial + 1.0 } else { serial };
    let seconds = (serial * 86_400.0).round();
    if seconds > i64::MAX as f64 {
        return None;
    }
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 30)?.and_hms_opt(0, 0, 0)?;
    let value = epoch.checked_add_signed(Duration::seconds(seconds as i64))?;
    Some(if value.time() == NaiveTime::MIN {
        value.format("%Y-%m-%d").to_string()
    } else {
        value.format("%Y-%m-%dT%H:%M:%S").to_string()
    })
}

fn cell_to_string(data: &Data) -> String {
    match data {
        Data::Empty => String::new(),
        Data::String(s) => s.clone(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => {
            excel_datetime_to_string(dt.as_f64()).unwrap_or_else(|| dt.to_string())
        }
        Data::DateTimeIso(s) => s.clone(),
        Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("{e:?}"),
    }
}

fn is_csv(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("csv"))
        .unwrap_or(false)
}

/// Liczy separatory poza polami w cudzysłowach.
fn count_unquoted(line: &str, delimiter: u8) -> usize {
    let mut in_quotes = false;
    let mut count = 0;
    for byte in line.bytes() {
        match byte {
            b'"' => in_quotes = !in_quotes,
            b if b == delimiter && !in_quotes => count += 1,
            _ => {}
        }
    }
    count
}

/// Wybiera separator o największej spójnej liczbie kolumn (> 1) w pierwszych 5 liniach.
fn sniff_delimiter(text: &str) -> u8 {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(5)
        .collect();
    let mut best = (0usize, b',');
    for candidate in [b',', b';', b'\t'] {
        let counts: Vec<usize> = lines
            .iter()
            .map(|line| count_unquoted(line, candidate))
            .collect();
        let Some(&first) = counts.first() else {
            continue;
        };
        if first == 0 || counts.iter().any(|&count| count != first) {
            continue;
        }
        if first > best.0 {
            best = (first, candidate);
        }
    }
    best.1
}

/// Zapewnia unikalność nagłówków („Imię”, „Imię (2)”, …).
fn deduplicate_headers(headers: Vec<String>) -> Vec<String> {
    let mut used: HashSet<String> = HashSet::new();
    headers
        .into_iter()
        .map(|header| {
            let mut candidate = header.clone();
            let mut suffix = 2;
            while used.contains(&candidate) {
                candidate = format!("{header} ({suffix})");
                suffix += 1;
            }
            used.insert(candidate.clone());
            candidate
        })
        .collect()
}

/// Wczytuje arkusz: (nagłówki, wiersze).
fn read_table(path: &Path) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    if !path.exists() {
        return Err(format!("Wybrany plik nie istnieje: {}", path.display()));
    }
    if is_csv(path) {
        read_csv(path)
    } else {
        read_xlsx(path)
    }
}

fn read_csv(path: &Path) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Nie udało się odczytać pliku CSV: {e}"))?;
    let bytes = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        bytes[3..].to_vec()
    } else {
        bytes
    };
    let text = String::from_utf8(bytes).map_err(|_| {
        "Nie udało się odczytać pliku CSV: wymagane kodowanie UTF-8 (zapisz plik jako CSV UTF-8).".to_string()
    })?;
    let delimiter = sniff_delimiter(&text);
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(true)
        .flexible(true)
        .from_reader(text.as_bytes());
    let mut headers: Vec<String> = reader
        .headers()
        .map_err(|e| format!("Nieprawidłowy nagłówek CSV: {e}"))?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();
    if headers.is_empty() || headers.iter().all(|h| h.is_empty()) {
        return Err("Plik CSV nie zawiera nagłówka kolumn.".into());
    }
    let mut rows = Vec::new();
    let mut max_width = headers.len();
    for record in reader.records() {
        let record = record.map_err(|e| format!("Nieprawidłowy wiersz CSV: {e}"))?;
        let row: Vec<String> = record.iter().map(|field| field.to_string()).collect();
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        max_width = max_width.max(row.len());
        rows.push(row);
    }
    for i in headers.len()..max_width {
        headers.push(format!("Kolumna {}", i + 1));
    }
    let headers = deduplicate_headers(headers);
    for row in &mut rows {
        row.resize(max_width, String::new());
    }
    Ok((headers, rows))
}

fn read_xlsx(path: &Path) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let mut workbook = open_workbook_auto(path)
        .map_err(|e| format!("Nie udało się otworzyć pliku .xlsx: {e}. Sprawdź, czy plik jest poprawnym skoroszytem Excela."))?;
    let sheet_name = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or_else(|| "Plik .xlsx nie zawiera żadnego arkusza.".to_string())?;
    let range = workbook
        .worksheet_range(&sheet_name)
        .map_err(|e| format!("Nie udało się odczytać arkusza „{sheet_name}”: {e}"))?;
    let mut iter = range.rows();
    let headers_row = iter
        .next()
        .ok_or_else(|| "Arkusz jest pusty.".to_string())?;
    let headers: Vec<String> = headers_row
        .iter()
        .map(|c| cell_to_string(c).trim().to_string())
        .collect();
    if headers.iter().all(|h| h.is_empty()) {
        return Err("Pierwszy wiersz arkusza musi zawierać nagłówki kolumn.".into());
    }
    let headers = deduplicate_headers(headers);
    let mut rows = Vec::new();
    for row in iter {
        let mut values = Vec::with_capacity(headers.len());
        for i in 0..headers.len() {
            values.push(row.get(i).map(cell_to_string).unwrap_or_default());
        }
        if values.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        rows.push(values);
    }
    Ok((headers, rows))
}

/// Podgląd pliku do kreatora importu.
pub fn import_preview(db: &Db, path: &Path) -> Result<ImportPreview, String> {
    let (headers, rows) = read_table(path)?;
    let columns = db.list_columns()?;
    let by_label: HashMap<String, &Column> = columns
        .iter()
        .map(|c| (normalize_header(&c.label), c))
        .collect();
    let by_key: HashMap<String, &Column> = columns
        .iter()
        .map(|c| (normalize_header(&c.key), c))
        .collect();
    let suggested_mapping = headers
        .iter()
        .map(|h| {
            let n = normalize_header(h);
            by_label
                .get(&n)
                .or_else(|| by_key.get(&n))
                .map(|c| c.id.clone())
        })
        .collect();
    Ok(ImportPreview {
        file_columns: headers,
        suggested_mapping,
        rows_count: rows.len(),
        sample_rows: rows.into_iter().take(5).collect(),
    })
}

fn parse_number(raw: &str) -> Option<f64> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{00a0}')
        .collect();
    let normalized = cleaned.replace(',', ".");
    normalized.parse::<f64>().ok()
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_lowercase().as_str() {
        "tak" | "true" | "1" | "x" | "yes" | "t" => Some(true),
        "nie" | "false" | "0" | "" | "no" | "n" => Some(false),
        _ => None,
    }
}

fn number_value(value: f64) -> Option<Value> {
    if value.fract() == 0.0 && value.abs() <= 9_007_199_254_740_992.0 {
        Some(Value::Number(serde_json::Number::from(value as i64)))
    } else {
        serde_json::Number::from_f64(value).map(Value::Number)
    }
}

fn coerce_value(col: &Column, raw: &str) -> Option<Value> {
    let raw_trimmed = raw.trim();
    if raw_trimmed.is_empty() {
        return None;
    }
    match col.col_type {
        ColumnType::Signature | ColumnType::Formula => None,
        ColumnType::Number => Some(
            parse_number(raw_trimmed)
                .and_then(number_value)
                .unwrap_or_else(|| Value::String(raw_trimmed.to_string())),
        ),
        ColumnType::Boolean => Some(Value::Bool(parse_bool(raw_trimmed).unwrap_or(false))),
        _ => Some(Value::String(raw_trimmed.to_string())),
    }
}

/// Wykonuje import z mapowaniem kolumn (istniejące, nowe lub pominięte).
pub fn import_apply(
    db: &Db,
    path: &Path,
    mappings: Vec<ColumnMapping>,
) -> Result<ImportSummary, String> {
    let (headers, rows) = read_table(path)?;
    let mut targets: Vec<(usize, Column)> = Vec::new();
    let mut created_columns = 0usize;
    let mut skipped_columns = 0usize;
    for mapping in mappings {
        let Some(index) = headers.iter().position(|h| h == &mapping.file_column) else {
            continue;
        };
        match mapping.target {
            ImportTarget::Skip => skipped_columns += 1,
            ImportTarget::Existing { column_id } => {
                let col = db.get_column(&column_id)?;
                targets.push((index, col));
            }
            ImportTarget::New { label, col_type } => {
                let col = db.add_column(&label, col_type, false, None)?;
                created_columns += 1;
                targets.push((index, col));
            }
        }
    }
    if targets.is_empty() {
        return Err("Nie wybrano żadnej kolumny do importu.".into());
    }
    let mut imported = 0usize;
    for row in rows {
        let mut values = Map::new();
        for (index, col) in &targets {
            if let Some(raw) = row.get(*index) {
                if let Some(value) = coerce_value(col, raw) {
                    values.insert(col.id.clone(), value);
                }
            }
        }
        if values.is_empty() {
            continue;
        }
        db.create_record(Some(values), false)?;
        imported += 1;
    }
    Ok(ImportSummary {
        imported_rows: imported,
        created_columns,
        skipped_columns,
    })
}

fn format_signed_at(signed_at: &str) -> String {
    match DateTime::parse_from_rfc3339(signed_at) {
        Ok(dt) => format!(
            "Podpisano ({})",
            dt.with_timezone(&Local).format("%Y-%m-%d %H:%M")
        ),
        Err(_) => format!("Podpisano ({signed_at})"),
    }
}

fn sorted_columns(db: &Db) -> Result<Vec<Column>, String> {
    db.list_columns()
}

/// Eksport do .xlsx (opcjonalnie z osadzonymi miniaturami podpisów PNG).
pub fn export_xlsx(db: &Db, path: &Path, embed_signatures: bool) -> Result<ExportSummary, String> {
    let columns = sorted_columns(db)?;
    let records = db.list_records()?;
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    worksheet
        .set_name("Opłatek")
        .map_err(|e| format!("Błąd arkusza: {e}"))?;
    let header_format = Format::new().set_bold().set_background_color(0xF1F5F9);
    for (index, col) in columns.iter().enumerate() {
        worksheet
            .write_string_with_format(0, index as u16, col.label.clone(), &header_format)
            .map_err(|e| format!("Błąd zapisu nagłówka: {e}"))?;
        let width = if col.col_type == ColumnType::Signature {
            28.0
        } else {
            20.0
        };
        worksheet
            .set_column_width(index as u16, width)
            .map_err(|e| format!("Błąd szerokości kolumny: {e}"))?;
    }
    let mut embedded = 0usize;
    for (row_index, record) in records.iter().enumerate() {
        let excel_row = (row_index + 1) as u32;
        for (col_index, col) in columns.iter().enumerate() {
            let excel_col = col_index as u16;
            if col.col_type == ColumnType::Signature {
                match record.signatures.get(&col.id) {
                    Some(sig) => {
                        if embed_signatures {
                            let png = db
                                .signature_blob(&record.id, &col.id)?
                                .ok_or_else(|| "Uszkodzony podpis: brak danych PNG.".to_string())?;
                            let image = Image::new_from_buffer(&png).map_err(|e| {
                                format!("Nie udało się osadzić podpisu w .xlsx: {e}")
                            })?;
                            worksheet
                                .set_row_height(excel_row, 36.0)
                                .map_err(|e| format!("Błąd wysokości wiersza: {e}"))?;
                            worksheet
                                .insert_image(excel_row, excel_col, &image)
                                .map_err(|e| {
                                    format!("Nie udało się osadzić podpisu w .xlsx: {e}")
                                })?;
                            embedded += 1;
                        } else {
                            worksheet
                                .write_string(
                                    excel_row,
                                    excel_col,
                                    format_signed_at(&sig.signed_at),
                                )
                                .map_err(|e| format!("Błąd zapisu komórki: {e}"))?;
                        }
                    }
                    None => {
                        worksheet
                            .write_string(excel_row, excel_col, "")
                            .map_err(|e| format!("Błąd zapisu komórki: {e}"))?;
                    }
                }
                continue;
            }
            let value = record.values.get(&col.id);
            match value {
                None | Some(Value::Null) => {
                    worksheet
                        .write_blank(excel_row, excel_col, &Format::default())
                        .map_err(|e| format!("Błąd zapisu komórki: {e}"))?;
                }
                Some(Value::Number(n)) => {
                    if let Some(f) = n.as_f64() {
                        worksheet
                            .write_number(excel_row, excel_col, f)
                            .map_err(|e| format!("Błąd zapisu komórki: {e}"))?;
                    }
                }
                Some(Value::Bool(b)) => {
                    worksheet
                        .write_boolean(excel_row, excel_col, *b)
                        .map_err(|e| format!("Błąd zapisu komórki: {e}"))?;
                }
                Some(other) => {
                    worksheet
                        .write_string(excel_row, excel_col, display_value(col, &record.values))
                        .map_err(|e| format!("Błąd zapisu komórki: {e}"))?;
                    let _ = other;
                }
            }
        }
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Nie udało się utworzyć katalogu docelowego: {e}"))?;
        }
    }
    workbook
        .save(path)
        .map_err(|e| format!("Nie udało się zapisać pliku .xlsx: {e}"))?;
    Ok(ExportSummary {
        path: path.display().to_string(),
        rows: records.len(),
        columns: columns.len(),
        embedded_signatures: embedded,
    })
}

/// Eksport do .csv (UTF-8 z BOM dla kompatybilności z Excelem).
pub fn export_csv(db: &Db, path: &Path) -> Result<ExportSummary, String> {
    let columns = sorted_columns(db)?;
    let records = db.list_records()?;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Nie udało się utworzyć katalogu docelowego: {e}"))?;
        }
    }
    let file = std::fs::File::create(path)
        .map_err(|e| format!("Nie udało się utworzyć pliku CSV: {e}"))?;
    let mut writer = std::io::BufWriter::new(file);
    writer
        .write_all("\u{feff}".as_bytes())
        .map_err(|e| format!("Błąd zapisu CSV: {e}"))?;
    let mut csv_writer = csv::WriterBuilder::new().from_writer(writer);
    csv_writer
        .write_record(columns.iter().map(|c| c.label.clone()))
        .map_err(|e| format!("Błąd zapisu nagłówka CSV: {e}"))?;
    for record in &records {
        let row: Vec<String> = columns
            .iter()
            .map(|col| {
                if col.col_type == ColumnType::Signature {
                    record
                        .signatures
                        .get(&col.id)
                        .map(|s| format_signed_at(&s.signed_at))
                        .unwrap_or_default()
                } else {
                    display_value(col, &record.values)
                }
            })
            .collect();
        csv_writer
            .write_record(row)
            .map_err(|e| format!("Błąd zapisu wiersza CSV: {e}"))?;
    }
    csv_writer
        .flush()
        .map_err(|e| format!("Błąd zapisu CSV: {e}"))?;
    Ok(ExportSummary {
        path: path.display().to_string(),
        rows: records.len(),
        columns: columns.len(),
        embedded_signatures: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ColumnType;
    use serde_json::json;

    fn sample_db() -> Db {
        let db = Db::open_in_memory().unwrap();
        let rec = db
            .create_record(
                Some(
                    [
                        ("imie".to_string(), json!("Żaneta")),
                        ("nazwisko".to_string(), json!("Łęcka-Świątek")),
                        ("ile".to_string(), json!(3)),
                    ]
                    .into_iter()
                    .collect(),
                ),
                false,
            )
            .unwrap();
        db.update_record(
            &rec.id,
            [("kiedy".to_string(), json!("2026-12-19"))]
                .into_iter()
                .collect(),
        )
        .unwrap();
        let png = {
            let mut out = Vec::new();
            {
                let mut encoder = png::Encoder::new(&mut out, 8, 4);
                encoder.set_color(png::ColorType::Rgba);
                encoder.set_depth(png::BitDepth::Eight);
                let mut writer = encoder.write_header().unwrap();
                writer.write_image_data(&[255u8; 8 * 4 * 4]).unwrap();
            }
            out
        };
        db.save_signature(&rec.id, "podpis", &png, "2026-12-19T14:30:00Z")
            .unwrap();
        db
    }

    #[test]
    fn xlsx_roundtrip_preserves_polish_characters() {
        let db = sample_db();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("eksport.xlsx");
        let summary = export_xlsx(&db, &path, false).unwrap();
        assert_eq!(summary.rows, 1);
        assert_eq!(summary.columns, 5);
        assert_eq!(summary.embedded_signatures, 0);
        assert!(path.exists());

        let preview = import_preview(&db, &path).unwrap();
        assert_eq!(
            preview.file_columns,
            vec!["Imię", "Nazwisko", "Ile", "Kiedy", "Podpis"]
        );
        assert_eq!(preview.rows_count, 1);
        assert_eq!(preview.sample_rows[0][0], "Żaneta");
        assert_eq!(preview.sample_rows[0][1], "Łęcka-Świątek");
        assert!(preview.sample_rows[0][4].starts_with("Podpisano"));
        // sugerowane mapowanie po etykietach
        assert_eq!(preview.suggested_mapping[0].as_deref(), Some("imie"));
        assert_eq!(preview.suggested_mapping[4].as_deref(), Some("podpis"));

        let mappings = preview
            .file_columns
            .iter()
            .cloned()
            .zip(preview.suggested_mapping.iter().cloned())
            .map(|(file_column, target)| ColumnMapping {
                file_column,
                target: match target {
                    Some(column_id) => ImportTarget::Existing { column_id },
                    None => ImportTarget::Skip,
                },
            })
            .collect();
        let imported = import_apply(&db, &path, mappings).unwrap();
        assert_eq!(imported.imported_rows, 1);
        let records = db.list_records().unwrap();
        assert_eq!(records.len(), 2);
        let last = records.last().unwrap();
        assert_eq!(last.values.get("imie"), Some(&json!("Żaneta")));
        assert_eq!(last.values.get("ile"), Some(&json!(3)));
        assert!(
            last.signatures.is_empty(),
            "tekstowy status podpisu nie importuje się jako podpis"
        );
    }

    #[test]
    fn xlsx_export_with_embedded_signature_images() {
        let db = sample_db();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("podpisy.xlsx");
        let summary = export_xlsx(&db, &path, true).unwrap();
        assert_eq!(summary.embedded_signatures, 1);
        assert!(std::fs::metadata(&path).unwrap().len() > 1000);
    }

    #[test]
    fn csv_roundtrip_with_semicolon_and_bom() {
        let db = sample_db();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("eksport.csv");
        let summary = export_csv(&db, &path).unwrap();
        assert_eq!(summary.rows, 1);
        let raw = std::fs::read(&path).unwrap();
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]), "BOM UTF-8");

        // Ręcznie zapisany plik z polskimi znakami i średnikiem.
        let manual = dir.path().join("import.csv");
        std::fs::write(&manual, "Imię;Nazwisko;Ile\nŁucja;Żółć;2\n").unwrap();
        let preview = import_preview(&db, &manual).unwrap();
        assert_eq!(preview.file_columns, vec!["Imię", "Nazwisko", "Ile"]);
        assert_eq!(preview.rows_count, 1);
        let mappings = vec![
            ColumnMapping {
                file_column: "Imię".into(),
                target: ImportTarget::Existing {
                    column_id: "imie".into(),
                },
            },
            ColumnMapping {
                file_column: "Nazwisko".into(),
                target: ImportTarget::New {
                    label: "Nazwisko".into(),
                    col_type: ColumnType::Text,
                },
            },
            ColumnMapping {
                file_column: "Ile".into(),
                target: ImportTarget::Existing {
                    column_id: "ile".into(),
                },
            },
        ];
        let summary = import_apply(&db, &manual, mappings).unwrap();
        assert_eq!(summary.imported_rows, 1);
        assert_eq!(summary.created_columns, 1);
        let records = db.list_records().unwrap();
        let last = records.last().unwrap();
        assert_eq!(last.values.get("imie"), Some(&json!("Łucja")));
        assert_eq!(last.values.get("ile"), Some(&json!(2)));
    }

    #[test]
    fn import_errors_are_polish_and_helpful() {
        let db = Db::open_in_memory().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("brak.xlsx");
        assert!(import_preview(&db, &missing)
            .unwrap_err()
            .contains("nie istnieje"));

        let bad = dir.path().join("zly.xlsx");
        std::fs::write(&bad, b"to nie excel").unwrap();
        let err = import_preview(&db, &bad).unwrap_err();
        assert!(err.contains(".xlsx"), "komunikat: {err}");

        let empty_csv = dir.path().join("pusty.csv");
        std::fs::write(&empty_csv, "").unwrap();
        assert!(import_preview(&db, &empty_csv)
            .unwrap_err()
            .contains("nagłówka"));
    }

    #[test]
    fn xlsx_datetime_serial_becomes_iso_date() {
        use calamine::{ExcelDateTime, ExcelDateTimeType};
        let date = Data::DateTime(ExcelDateTime::new(
            46375.0,
            ExcelDateTimeType::DateTime,
            false,
        ));
        assert_eq!(cell_to_string(&date), "2026-12-19");
        let with_time = Data::DateTime(ExcelDateTime::new(
            46375.25,
            ExcelDateTimeType::DateTime,
            false,
        ));
        assert_eq!(cell_to_string(&with_time), "2026-12-19T06:00:00");
    }

    #[test]
    fn csv_delimiter_sniffing_ignores_quoted_separators() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quoted.csv");
        // Tabulator w cudzysłowie w nagłówku nie może wybrać tabulatora jako separatora.
        std::fs::write(&path, "\"Imię\tNazwisko\",Ile\nJan,3\n").unwrap();
        let (headers, rows) = read_csv(&path).unwrap();
        assert_eq!(headers, vec!["Imię\tNazwisko", "Ile"]);
        assert_eq!(rows, vec![vec!["Jan".to_string(), "3".to_string()]]);
    }

    #[test]
    fn csv_keeps_all_fields_and_makes_headers_unique() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("extra.csv");
        std::fs::write(&path, "Imię,Imię,Ile\nŻaneta,Ż,3\nJan,Janusz,4,nadmiar\n").unwrap();
        let (headers, rows) = read_csv(&path).unwrap();
        assert_eq!(headers, vec!["Imię", "Imię (2)", "Ile", "Kolumna 4"]);
        assert_eq!(rows[0], vec!["Żaneta", "Ż", "3", ""]);
        assert_eq!(rows[1], vec!["Jan", "Janusz", "4", "nadmiar"]);
    }

    #[test]
    fn xlsx_import_with_polish_header_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.xlsx");
        {
            let mut wb = Workbook::new();
            let ws = wb.add_worksheet();
            ws.write_string(0, 0, "Imię").unwrap();
            ws.write_string(0, 1, "Liczba sztuk").unwrap();
            ws.write_string(1, 0, "Gżegżółka").unwrap();
            ws.write_number(1, 1, 7.0).unwrap();
            ws.write_string(2, 0, "Ćma").unwrap();
            ws.write_number(2, 1, 1.0).unwrap();
            wb.save(&path).unwrap();
        }
        let db = Db::open_in_memory().unwrap();
        let preview = import_preview(&db, &path).unwrap();
        assert_eq!(preview.file_columns, vec!["Imię", "Liczba sztuk"]);
        assert_eq!(preview.rows_count, 2);
        let mappings = vec![
            ColumnMapping {
                file_column: "Imię".into(),
                target: ImportTarget::Existing {
                    column_id: "imie".into(),
                },
            },
            ColumnMapping {
                file_column: "Liczba sztuk".into(),
                target: ImportTarget::New {
                    label: "Liczba sztuk".into(),
                    col_type: ColumnType::Number,
                },
            },
        ];
        let summary = import_apply(&db, &path, mappings).unwrap();
        assert_eq!(summary.imported_rows, 2);
        let records = db.list_records().unwrap();
        assert_eq!(records[0].values.get("imie"), Some(&json!("Gżegżółka")));
        assert_eq!(records[1].values.get("imie"), Some(&json!("Ćma")));
        let new_col = db
            .list_columns()
            .unwrap()
            .into_iter()
            .find(|c| c.label == "Liczba sztuk")
            .unwrap();
        assert_eq!(records[0].values.get(&new_col.id), Some(&json!(7)));
        assert_eq!(records[1].values.get(&new_col.id), Some(&json!(1)));
    }
}
