//! Demo headless: uruchamia serwer LAN bez GUI i wypisuje dane parowania.
//!
//! Użycie:
//!   cargo run --bin ws_demo                 # sam serwer (do ręcznego testu tabletem)
//!   cargo run --bin ws_demo -- --auto-request   # po połączeniu tabletu wysyła SIGNATURE_REQUEST
//!
//! Do testu E2E bez tabletu użyj `scripts/mock_tablet_client.py`.

use std::time::Duration;

use oplatek_lib::db::Db;
use oplatek_lib::pairing::build_pairing_info;
use oplatek_lib::ws::{bind_lan_listener, router, HubConfig, ServerContext};

#[tokio::main]
async fn main() -> Result<(), String> {
    let auto_request = std::env::args().any(|arg| arg == "--auto-request");
    let db = Db::open_in_memory()?;
    let token = db.session_token()?;
    let host_name = hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .unwrap_or_else(|| "OPLATEK-DEMO".into());
    let listener = bind_lan_listener()?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Błąd gniazda: {e}"))?
        .port();
    let listener =
        tokio::net::TcpListener::from_std(listener).map_err(|e| format!("Błąd gniazda: {e}"))?;

    let ctx = ServerContext {
        db,
        hub: oplatek_lib::ws::Hub::new(),
        host_name: host_name.clone(),
        token: token.clone(),
        config: HubConfig::default(),
    };
    let pairing = build_pairing_info(port, &token, &host_name, None, None)?;
    println!("Serwer LAN: {}", pairing.ws_url);
    println!("Token: {}", pairing.token);
    println!("Dane parowania (JSON do QR): {}", pairing.pairing_json);
    if let Some(warning) = pairing.warning {
        println!("Uwaga: {warning}");
    }
    println!("Ctrl+C kończy demonstrację.");
    use std::io::Write;
    let _ = std::io::stdout().flush();

    let app = router(ctx.clone());
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
    });

    if auto_request {
        let ctx = ctx.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(300)).await;
                if ctx.hub.status().connected {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    let record = match ctx.db.create_record(None, true) {
                        Ok(record) => record,
                        Err(err) => {
                            println!("[auto] błąd tworzenia wiersza: {err}");
                            return;
                        }
                    };
                    match ctx.hub.request_signature(&ctx, &record.id, "podpis") {
                        Ok(info) => {
                            println!("[auto] wysłano SIGNATURE_REQUEST {}", info.request_id)
                        }
                        Err(err) => println!("[auto] nie wysłano żądania: {err}"),
                    }
                    break;
                }
            }
        });
    }

    let status_task = tokio::spawn(async move {
        let mut last = String::new();
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let status = ctx.hub.status();
            let summary = format!(
                "connected={} device={:?} pending={:?}",
                status.connected,
                status.device_name,
                status
                    .pending_request
                    .as_ref()
                    .map(|p| p.request_id.clone())
            );
            if summary != last {
                println!("[status] {summary}");
                let _ = std::io::stdout().flush();
                last = summary;
            }
        }
    });

    tokio::signal::ctrl_c()
        .await
        .map_err(|e| format!("Błąd sygnału: {e}"))?;
    status_task.abort();
    server.abort();
    Ok(())
}
