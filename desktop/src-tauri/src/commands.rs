//! Komendy Tauri (mostek backend <-> frontend).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tauri::State;

use crate::db::Db;
use crate::import_export::{self, ColumnMapping, ExportSummary, ImportPreview, ImportSummary};
use crate::models::{Column, ColumnType, Record, Table, Template};
use crate::pairing::{build_pairing_info, NetworkInterface, PairingInfo};
use crate::pdf;
use crate::ws::{PendingRequestInfo, ServerContext, TabletStatus};

/// Uchwyt uruchomionego serwera LAN.
pub struct ServerHandle {
    pub port: u16,
    pub ctx: ServerContext,
}

/// Stan aplikacji zarządzany przez Tauri.
pub struct AppState {
    pub db: Db,
    pub server: Mutex<Option<ServerHandle>>,
    /// Katalog pobranych czcionek (`%APPDATA%\pl.oplatek.katalog\fonts`).
    pub fonts_dir: PathBuf,
}

/// Nazwa komputera gospodarza.
pub fn host_name() -> String {
    hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "OPLATEK-PC".to_string())
}

/// Informacje o połączeniu tablet–desktop (QR, adres, token, interfejsy).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionInfo {
    pub host_name: String,
    pub port: u16,
    pub server_running: bool,
    pub token: String,
    pub selected_ip: String,
    pub ws_url: String,
    pub interfaces: Vec<NetworkInterface>,
    pub qr_svg: String,
    pub pairing_json: String,
    pub warning: Option<String>,
}

fn pairing_to_connection_info(
    pairing: PairingInfo,
    server_running: bool,
    extra_warning: Option<String>,
) -> ConnectionInfo {
    let warning = match (pairing.warning, extra_warning) {
        (Some(a), Some(b)) => Some(format!("{a} {b}")),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    ConnectionInfo {
        host_name: pairing.host_name,
        port: pairing.port,
        server_running,
        token: pairing.token,
        selected_ip: pairing.selected_ip,
        ws_url: pairing.ws_url,
        interfaces: pairing.interfaces,
        qr_svg: pairing.qr_svg,
        pairing_json: pairing.pairing_json,
        warning,
    }
}

fn connection_info(state: &AppState) -> Result<ConnectionInfo, String> {
    let token = state.db.session_token()?;
    let saved_ip = state.db.get_setting("lan_ip")?;
    let guard = state.server.lock().unwrap_or_else(|p| p.into_inner());
    let (port, server_running, host) = match guard.as_ref() {
        Some(handle) => (handle.port, true, handle.ctx.host_name.clone()),
        None => (crate::ws::DEFAULT_PORT_START, false, host_name()),
    };
    drop(guard);
    let pairing = build_pairing_info(port, &token, &host, None, saved_ip.as_deref())?;
    let server_warning = if server_running {
        None
    } else {
        Some(
            "Serwer LAN nie jest uruchomiony. Zrestartuj aplikację, aby spróbować ponownie."
                .to_string(),
        )
    };
    Ok(pairing_to_connection_info(
        pairing,
        server_running,
        server_warning,
    ))
}

fn server_context(state: &AppState) -> Result<ServerContext, String> {
    state
        .server
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .map(|handle| handle.ctx.clone())
        .ok_or_else(|| "Serwer LAN nie jest uruchomiony.".to_string())
}

fn path_from_string(path: String) -> PathBuf {
    PathBuf::from(path)
}

// ---------- Połączenie / parowanie ----------

#[tauri::command]
pub async fn get_connection_info(state: State<'_, AppState>) -> Result<ConnectionInfo, String> {
    connection_info(state.inner())
}

#[tauri::command]
pub async fn select_interface(
    ip: String,
    state: State<'_, AppState>,
) -> Result<ConnectionInfo, String> {
    state.db.set_setting("lan_ip", &ip)?;
    connection_info(state.inner())
}

#[tauri::command]
pub async fn get_tablet_status(state: State<'_, AppState>) -> Result<TabletStatus, String> {
    Ok(server_context(state.inner())?.hub.status())
}

#[tauri::command]
pub async fn request_signature(
    record_id: String,
    column_id: String,
    state: State<'_, AppState>,
) -> Result<PendingRequestInfo, String> {
    let ctx = server_context(state.inner())?;
    ctx.hub.request_signature(&ctx, &record_id, &column_id)
}

#[tauri::command]
pub async fn cancel_signature_request(state: State<'_, AppState>) -> Result<bool, String> {
    server_context(state.inner())?.hub.cancel_pending(None)
}

// ---------- Tabele (katalogi) ----------

#[tauri::command]
pub async fn list_tables(state: State<'_, AppState>) -> Result<Vec<Table>, String> {
    state.db.list_tables()
}

/// Identyfikator aktywnej tabeli (do przywrócenia wyboru w UI).
#[tauri::command]
pub async fn get_active_table_id(state: State<'_, AppState>) -> Result<String, String> {
    state.db.active_table_id()
}

#[tauri::command]
pub async fn create_table(name: String, state: State<'_, AppState>) -> Result<Table, String> {
    state.db.create_table(&name)
}

#[tauri::command]
pub async fn rename_table(
    id: String,
    name: String,
    state: State<'_, AppState>,
) -> Result<Table, String> {
    state.db.rename_table(&id, &name)
}

#[tauri::command]
pub async fn delete_table(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_table(&id)
}

#[tauri::command]
pub async fn set_active_table(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.set_active_table(&id)
}

// ---------- Kolumny ----------

#[tauri::command]
pub async fn get_columns(state: State<'_, AppState>) -> Result<Vec<Column>, String> {
    state.db.list_columns()
}

#[tauri::command]
pub async fn add_column(
    label: String,
    col_type: String,
    required: bool,
    formula: Option<String>,
    state: State<'_, AppState>,
) -> Result<Column, String> {
    let col_type = ColumnType::parse(&col_type)?;
    state.db.add_column(&label, col_type, required, formula)
}

#[tauri::command]
pub async fn update_column(
    id: String,
    label: Option<String>,
    col_type: Option<String>,
    required: Option<bool>,
    formula: Option<String>,
    state: State<'_, AppState>,
) -> Result<Column, String> {
    let col_type = match col_type {
        Some(value) => Some(ColumnType::parse(&value)?),
        None => None,
    };
    state
        .db
        .update_column(&id, label, col_type, required, formula)
}

#[tauri::command]
pub async fn delete_column(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_column(&id)
}

#[tauri::command]
pub async fn reorder_columns(
    ids: Vec<String>,
    state: State<'_, AppState>,
) -> Result<Vec<Column>, String> {
    state.db.reorder_columns(&ids)
}

// ---------- Wiersze ----------

#[tauri::command]
pub async fn list_records(state: State<'_, AppState>) -> Result<Vec<Record>, String> {
    state.db.list_records()
}

#[tauri::command]
pub async fn create_record(state: State<'_, AppState>) -> Result<Record, String> {
    state.db.create_record(None, true)
}

#[tauri::command]
pub async fn update_record(
    id: String,
    values: Map<String, Value>,
    state: State<'_, AppState>,
) -> Result<Record, String> {
    state.db.update_record(&id, values)
}

#[tauri::command]
pub async fn delete_record(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_record(&id)
}

/// Oznacza wiersz jako ukończony lub przywraca go (bez usuwania z tabeli).
#[tauri::command]
pub async fn set_record_done(
    id: String,
    done: bool,
    state: State<'_, AppState>,
) -> Result<Record, String> {
    state.db.set_record_done(&id, done)
}

// ---------- Podpisy ----------

#[tauri::command]
pub async fn clear_signature(
    record_id: String,
    column_id: String,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    state.db.clear_signature(&record_id, &column_id)
}

#[tauri::command]
pub async fn clear_all_signatures(state: State<'_, AppState>) -> Result<usize, String> {
    state.db.clear_all_signatures()
}

// ---------- Szablony ----------

#[tauri::command]
pub async fn list_templates(state: State<'_, AppState>) -> Result<Vec<Template>, String> {
    state.db.list_templates()
}

#[tauri::command]
pub async fn get_template(id: String, state: State<'_, AppState>) -> Result<Template, String> {
    state.db.get_template(&id)
}

#[tauri::command]
pub async fn save_template(
    template: Template,
    state: State<'_, AppState>,
) -> Result<Template, String> {
    state.db.save_template(template)
}

#[tauri::command]
pub async fn delete_template(id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.db.delete_template(&id)
}

// ---------- Import / eksport ----------

#[tauri::command]
pub async fn export_xlsx(
    path: String,
    embed_signatures: bool,
    state: State<'_, AppState>,
) -> Result<ExportSummary, String> {
    let db = state.db.clone();
    let path = path_from_string(path);
    tauri::async_runtime::spawn_blocking(move || {
        import_export::export_xlsx(&db, &path, embed_signatures)
    })
    .await
    .map_err(|e| format!("Błąd zadania eksportu: {e}"))?
}

#[tauri::command]
pub async fn export_csv(path: String, state: State<'_, AppState>) -> Result<ExportSummary, String> {
    let db = state.db.clone();
    let path = path_from_string(path);
    tauri::async_runtime::spawn_blocking(move || import_export::export_csv(&db, &path))
        .await
        .map_err(|e| format!("Błąd zadania eksportu: {e}"))?
}

#[tauri::command]
pub async fn import_preview(
    path: String,
    state: State<'_, AppState>,
) -> Result<ImportPreview, String> {
    let db = state.db.clone();
    let path = path_from_string(path);
    tauri::async_runtime::spawn_blocking(move || import_export::import_preview(&db, &path))
        .await
        .map_err(|e| format!("Błąd zadania importu: {e}"))?
}

#[tauri::command]
pub async fn import_apply(
    path: String,
    mappings: Vec<ColumnMapping>,
    state: State<'_, AppState>,
) -> Result<ImportSummary, String> {
    let db = state.db.clone();
    let path = path_from_string(path);
    tauri::async_runtime::spawn_blocking(move || import_export::import_apply(&db, &path, mappings))
        .await
        .map_err(|e| format!("Błąd zadania importu: {e}"))?
}

/// Parametry opcjonalne importu (zachowane dla zgodności kontraktu z frontendem).
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PdfOptions {
    #[serde(default)]
    pub open_after_save: bool,
}

#[tauri::command]
pub async fn generate_pdf(
    record_id: Option<String>,
    template_id: String,
    path: String,
    state: State<'_, AppState>,
) -> Result<ExportSummary, String> {
    let db = state.db.clone();
    let fonts_dir = state.fonts_dir.clone();
    let path = path_from_string(path);
    tauri::async_runtime::spawn_blocking(move || {
        let document =
            pdf::render_records_pdf(&db, &template_id, record_id.as_deref(), Some(&fonts_dir))?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Nie udało się utworzyć katalogu docelowego: {e}"))?;
            }
        }
        std::fs::write(&path, &document.pdf)
            .map_err(|e| format!("Nie udało się zapisać pliku PDF: {e}"))?;
        Ok(ExportSummary {
            path: path.display().to_string(),
            rows: document.rows,
            columns: 1,
            embedded_signatures: 0,
        })
    })
    .await
    .map_err(|e| format!("Błąd zadania generowania PDF: {e}"))?
}

// ---------- Obrazy ----------

/// Limit rozmiaru obrazu wczytywanego do szablonu dokumentu.
const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;

/// Rozpoznaje PNG/JPEG po magic bytes i koduje obraz jako data URL.
fn image_data_url(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("Obraz jest za duży (limit 5 MB).".to_string());
    }
    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else {
        return Err("Nieobsługiwany format obrazu (dozwolone: PNG, JPEG).".to_string());
    };
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{mime};base64,{encoded}"))
}

fn read_image_data_url_sync(path: &Path) -> Result<String, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Nie udało się odczytać pliku obrazu: {e}"))?;
    image_data_url(&bytes)
}

/// Odczyt obrazu z dysku jako data URL (PNG/JPEG, limit 5 MB).
#[tauri::command]
pub async fn read_image_data_url(path: String) -> Result<String, String> {
    let path = path_from_string(path);
    tauri::async_runtime::spawn_blocking(move || read_image_data_url_sync(&path))
        .await
        .map_err(|e| format!("Błąd zadania odczytu obrazu: {e}"))?
}

// ---------- Czcionki ----------

/// Lista rodzin czcionek: wbudowane (offline) + pobrane przez użytkownika.
#[tauri::command]
pub fn list_font_families(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let mut families: Vec<String> = pdf::BUILTIN_FONT_FAMILIES
        .iter()
        .map(|family| family.name.to_string())
        .collect();
    for (family, _) in pdf::load_user_fonts(&state.fonts_dir) {
        if !families
            .iter()
            .any(|known| known.eq_ignore_ascii_case(&family))
        {
            families.push(family);
        }
    }
    Ok(families)
}

/// Pierwszy adres TTF w CSS Google Fonts.
fn first_ttf_url(css: &str) -> Option<String> {
    let lower = css.to_ascii_lowercase();
    let mut offset = 0;
    while let Some(found) = lower[offset..].find("url(") {
        let start = offset + found + 4;
        let end = start + lower[start..].find(')')?;
        let url = css[start..end].trim().trim_matches(['"', '\'']).trim();
        if url.to_ascii_lowercase().contains(".ttf") {
            return Some(url.to_string());
        }
        offset = end + 1;
    }
    None
}

/// Nazwa rodziny z adresu CSS Google Fonts (`family=PT+Serif:...`).
fn google_fonts_family(url: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    for pair in query.split('&') {
        let Some(value) = pair.strip_prefix("family=") else {
            continue;
        };
        let name = value.split(':').next()?.replace('+', " ");
        let name = name.trim();
        if !name.is_empty() {
            return Some(name.to_string());
        }
    }
    None
}

/// Bezpieczna nazwa pliku czcionki (bez ścieżek i znaków spoza alfabetu).
fn safe_font_name(name: &str) -> String {
    let mut out = String::new();
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() || matches!(ch, ' ' | '-' | '_') {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches([' ', '-']);
    let short: String = out.chars().take(80).collect();
    if short.is_empty() {
        "font".to_string()
    } else {
        short
    }
}

fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Adres musi zaczynać się od http:// lub https://.".to_string());
    }
    // Domyślny provider ureq to Rustls; w tej kompilacji używamy systemowego TLS.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .into();
    let mut response = agent
        .get(url)
        .call()
        .map_err(|e| format!("Nie udało się pobrać czcionki: {e}"))?;
    if let Some(length) = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<usize>().ok())
    {
        if length > pdf::MAX_FONT_BYTES {
            return Err("Czcionka jest za duża (limit 10 MB).".to_string());
        }
    }
    let bytes = response
        .body_mut()
        .read_to_vec()
        .map_err(|e| format!("Nie udało się odczytać czcionki: {e}"))?;
    if bytes.len() > pdf::MAX_FONT_BYTES {
        return Err("Czcionka jest za duża (limit 10 MB).".to_string());
    }
    Ok(bytes)
}

/// Pobiera czcionkę TTF/OTF z bezpośredniego adresu albo CSS Google Fonts
/// i zapisuje ją w katalogu czcionek użytkownika. Zwraca nazwę rodziny.
pub fn download_font(url: &str, fonts_dir: &Path) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("Podaj adres czcionki.".to_string());
    }
    let (font_url, family) = if url.contains("fonts.googleapis.com/css") {
        let css = String::from_utf8(fetch_bytes(url)?)
            .map_err(|_| "Google Fonts zwróciło nieczytelny CSS.".to_string())?;
        let font_url = first_ttf_url(&css)
            .ok_or_else(|| "Nie znaleziono czcionki TTF w odpowiedzi Google Fonts.".to_string())?;
        let family = google_fonts_family(url).unwrap_or_else(|| {
            pdf::family_from_file_name(font_url.rsplit('/').next().unwrap_or("font.ttf"))
        });
        (font_url, family)
    } else {
        let file_name = url
            .split(['?', '#'])
            .next()
            .unwrap_or(url)
            .rsplit('/')
            .next()
            .unwrap_or("font.ttf");
        (url.to_string(), pdf::family_from_file_name(file_name))
    };
    let bytes = fetch_bytes(&font_url)?;
    if !pdf::is_font_data(&bytes) {
        return Err("Pobrany plik nie jest czcionką TTF/OTF.".to_string());
    }
    let family = family.trim();
    let family = if family.is_empty() { "Font" } else { family };
    std::fs::create_dir_all(fonts_dir)
        .map_err(|e| format!("Nie udało się utworzyć katalogu czcionek: {e}"))?;
    let path = fonts_dir.join(format!("{}.ttf", safe_font_name(family)));
    std::fs::write(&path, &bytes).map_err(|e| format!("Nie udało się zapisać czcionki: {e}"))?;
    Ok(family.to_string())
}

/// Pobiera czcionkę z linku Google Fonts (CSS) lub bezpośredniego URL i zwraca rodzinę.
#[tauri::command]
pub async fn download_font_from_url(
    url: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let fonts_dir = state.fonts_dir.clone();
    tauri::async_runtime::spawn_blocking(move || download_font(&url, &fonts_dir))
        .await
        .map_err(|e| format!("Błąd zadania pobierania czcionki: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_name_is_not_empty() {
        assert!(!host_name().trim().is_empty());
    }

    #[test]
    fn pairing_info_without_server_still_builds_qr() {
        let db = Db::open_in_memory().unwrap();
        let token = db.session_token().unwrap();
        let pairing = build_pairing_info(8765, &token, "BIURO-PC", None, None).unwrap();
        let info = pairing_to_connection_info(pairing, false, Some("brak serwera".into()));
        assert_eq!(info.port, 8765);
        assert!(!info.server_running);
        assert!(info.qr_svg.contains("<svg"));
        assert!(info.warning.unwrap().contains("brak serwera"));
    }

    #[test]
    fn first_ttf_url_picks_truetype_source() {
        let css = "@font-face { font-family: 'Lato'; src: url(https://fonts.gstatic.com/s/lato/a.woff2) format('woff2'); }\n@font-face { src: url(\"https://fonts.gstatic.com/s/lato/a.ttf\") format('truetype'); }";
        assert_eq!(
            first_ttf_url(css).as_deref(),
            Some("https://fonts.gstatic.com/s/lato/a.ttf")
        );
        assert_eq!(
            first_ttf_url("@font-face { src: url(x.woff2) format('woff2'); }"),
            None
        );
    }

    #[test]
    fn google_fonts_family_parsed_from_css_url() {
        assert_eq!(
            google_fonts_family(
                "https://fonts.googleapis.com/css2?family=PT+Serif:ital,wght@0,400&display=swap"
            )
            .as_deref(),
            Some("PT Serif")
        );
        assert_eq!(
            google_fonts_family("https://fonts.googleapis.com/css2?display=swap"),
            None
        );
    }

    #[test]
    fn download_rejects_invalid_url_without_network() {
        let dir = std::env::temp_dir();
        assert!(download_font("", &dir).is_err());
        assert!(download_font("ftp://example.com/font.ttf", &dir).is_err());
        assert!(download_font("nie-adres", &dir).is_err());
    }

    #[test]
    fn safe_font_name_strips_paths() {
        assert_eq!(safe_font_name("PT Serif"), "PT Serif");
        assert_eq!(safe_font_name("../Lato:bold"), "Lato-bold");
        assert_eq!(safe_font_name("   "), "font");
    }

    #[test]
    fn image_data_url_detects_png_and_jpeg() {
        let png = image_data_url(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A]).unwrap();
        assert!(png.starts_with("data:image/png;base64,"));
        let jpeg = image_data_url(&[0xFF, 0xD8, 0xFF, 0xE0]).unwrap();
        assert!(jpeg.starts_with("data:image/jpeg;base64,"));
        assert!(image_data_url(b"nie obraz").is_err());
    }
}
