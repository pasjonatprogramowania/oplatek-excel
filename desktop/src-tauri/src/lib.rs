//! Aplikacja desktopowa „Katalog opłatka” (Tauri v2 + Axum + SQLite + Typst).

pub mod commands;
pub mod db;
pub mod formula;
pub mod import_export;
pub mod models;
pub mod pairing;
pub mod pdf;
pub mod protocol;
pub mod ws;

use std::sync::Mutex;

use commands::AppState;
use tauri::{Emitter, Manager};
use ws::{HubConfig, HubEvent, ServerContext};

/// Uruchamia aplikację Tauri: bazę SQLite, serwer LAN oraz mostek zdarzeń do UI.
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Nie udało się ustalić katalogu danych aplikacji: {e}"))?;
            let db_path = data_dir.join("oplatek.db");
            let db = db::Db::open(&db_path)?;
            let token = db.session_token()?;
            let host = commands::host_name();
            let ctx = ServerContext {
                db: db.clone(),
                hub: ws::Hub::new(),
                host_name: host,
                token,
                config: HubConfig::default(),
            };

            // Serwer LAN (HTTP + WebSocket) na pierwszym wolnym porcie z zakresu 8765–8775.
            let server = match ws::bind_lan_listener() {
                Ok(listener) => {
                    let port = listener
                        .local_addr()
                        .map(|a| a.port())
                        .unwrap_or(ws::DEFAULT_PORT_START);
                    let app_ctx = ctx.clone();
                    tauri::async_runtime::spawn(async move {
                        match tokio::net::TcpListener::from_std(listener) {
                            Ok(listener) => {
                                let app = ws::router(app_ctx)
                                    .into_make_service_with_connect_info::<std::net::SocketAddr>();
                                if let Err(err) = axum::serve(listener, app).await {
                                    eprintln!("Serwer LAN zakończył działanie: {err}");
                                }
                            }
                            Err(err) => eprintln!("Nie udało się uruchomić serwera LAN: {err}"),
                        }
                    });
                    Some(commands::ServerHandle {
                        port,
                        ctx: ctx.clone(),
                    })
                }
                Err(err) => {
                    eprintln!("{err}");
                    None
                }
            };

            // Mostek zdarzeń huba -> eventy Tauri (frontend nasłuchuje przez @tauri-apps/api/event).
            let mut events = ctx.hub.subscribe();
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    match events.recv().await {
                        Ok(HubEvent::Status(status)) => {
                            let _ = handle.emit("tablet-status", status);
                        }
                        Ok(HubEvent::SignatureSaved {
                            request_id,
                            record_id,
                            column_id,
                            signed_at,
                        }) => {
                            let _ = handle.emit(
                                "signature-saved",
                                serde_json::json!({
                                    "requestId": request_id,
                                    "recordId": record_id,
                                    "columnId": column_id,
                                    "signedAt": signed_at,
                                }),
                            );
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
            });

            app.manage(AppState {
                db,
                server: Mutex::new(server),
                fonts_dir: data_dir.join("fonts"),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_connection_info,
            commands::select_interface,
            commands::get_tablet_status,
            commands::request_signature,
            commands::cancel_signature_request,
            commands::list_tables,
            commands::get_active_table_id,
            commands::create_table,
            commands::rename_table,
            commands::delete_table,
            commands::set_active_table,
            commands::get_columns,
            commands::add_column,
            commands::update_column,
            commands::delete_column,
            commands::reorder_columns,
            commands::list_records,
            commands::create_record,
            commands::update_record,
            commands::delete_record,
            commands::set_record_done,
            commands::clear_signature,
            commands::clear_all_signatures,
            commands::list_templates,
            commands::get_template,
            commands::save_template,
            commands::delete_template,
            commands::export_xlsx,
            commands::export_csv,
            commands::import_preview,
            commands::import_apply,
            commands::generate_pdf,
            commands::read_image_data_url,
            commands::list_font_families,
            commands::download_font_from_url,
        ])
        .run(tauri::generate_context!())
        .expect("błąd uruchamiania aplikacji Tauri");
}
