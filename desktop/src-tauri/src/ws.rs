//! Serwer LAN (Axum HTTP + WebSocket) oraz stan połączenia tabletu.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine;
use chrono::{SecondsFormat, Utc};
use futures_util::{SinkExt, StreamExt};
use tokio::sync::{broadcast, mpsc};

use crate::db::{now_iso, Db};
use crate::models::{display_value, Column, ColumnType, Record};
use crate::protocol::{
    validate_png, AuthPayload, DesktopToTablet, SignatureAckPayload, SignatureRequestPayload,
    SignatureSubmittedPayload, TabletToDesktop, MAX_FRAME_BYTES, MAX_PNG_BYTES, PROTOCOL_VERSION,
};

/// Konfiguracja czasów protokołu (domyślnie: heartbeat 10 s, bezczynność 35 s, autoryzacja 10 s).
#[derive(Debug, Clone, Copy)]
pub struct HubConfig {
    pub ping_interval: Duration,
    pub idle_timeout: Duration,
    pub auth_timeout: Duration,
}

impl Default for HubConfig {
    fn default() -> Self {
        Self {
            ping_interval: Duration::from_secs(10),
            idle_timeout: Duration::from_secs(35),
            auth_timeout: Duration::from_secs(10),
        }
    }
}

/// Kontekst współdzielony przez serwer WS i komendy Tauri.
#[derive(Clone)]
pub struct ServerContext {
    pub db: Db,
    pub hub: Hub,
    pub host_name: String,
    pub token: String,
    pub config: HubConfig,
}

/// Oczekujące żądanie podpisu (widoczne też w UI).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PendingRequestInfo {
    pub request_id: String,
    pub record_id: String,
    pub column_id: String,
    pub title: String,
    pub subtitle: String,
    pub created_at: String,
}

/// Stan połączenia tabletu wysyłany do frontendu.
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TabletStatus {
    pub connected: bool,
    pub device_name: Option<String>,
    pub platform: Option<String>,
    pub connected_at: Option<String>,
    pub last_heartbeat_at: Option<String>,
    pub pending_request: Option<PendingRequestInfo>,
}

/// Zdarzenia huba (mostkowane do eventów Tauri).
#[derive(Debug, Clone)]
pub enum HubEvent {
    Status(TabletStatus),
    SignatureSaved {
        request_id: String,
        record_id: String,
        column_id: String,
        signed_at: String,
    },
}

struct ActiveTablet {
    conn_id: u64,
    tx: mpsc::UnboundedSender<DesktopToTablet>,
    device_name: String,
    platform: String,
    connected_at: String,
    last_heartbeat: Instant,
    last_heartbeat_at: String,
}

struct HubInner {
    active: Option<ActiveTablet>,
    pending: Option<PendingRequestInfo>,
    next_conn_id: u64,
}

/// Współdzielony stan połączenia tablet–desktop.
#[derive(Clone)]
pub struct Hub {
    inner: Arc<Mutex<HubInner>>,
    events: broadcast::Sender<HubEvent>,
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

impl Hub {
    pub fn new() -> Self {
        let (events, _) = broadcast::channel(128);
        Self {
            inner: Arc::new(Mutex::new(HubInner {
                active: None,
                pending: None,
                next_conn_id: 1,
            })),
            events,
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<HubEvent> {
        self.events.subscribe()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HubInner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn emit(&self, event: HubEvent) {
        let _ = self.events.send(event);
    }

    fn status_locked(inner: &HubInner) -> TabletStatus {
        match &inner.active {
            Some(active) => TabletStatus {
                connected: true,
                device_name: Some(active.device_name.clone()),
                platform: Some(active.platform.clone()),
                connected_at: Some(active.connected_at.clone()),
                last_heartbeat_at: Some(active.last_heartbeat_at.clone()),
                pending_request: inner.pending.clone(),
            },
            None => TabletStatus {
                connected: false,
                device_name: None,
                platform: None,
                connected_at: None,
                last_heartbeat_at: None,
                pending_request: None,
            },
        }
    }

    pub fn status(&self) -> TabletStatus {
        let inner = self.lock();
        Self::status_locked(&inner)
    }

    fn emit_status(&self) {
        self.emit(HubEvent::Status(self.status()));
    }

    pub fn next_conn_id(&self) -> u64 {
        let mut inner = self.lock();
        let id = inner.next_conn_id;
        inner.next_conn_id += 1;
        id
    }

    /// Rejestruje nowe uwierzytelnione połączenie (zastępuje poprzednie i czyści nieaktualne żądanie).
    pub fn register(
        &self,
        conn_id: u64,
        tx: mpsc::UnboundedSender<DesktopToTablet>,
        device_name: String,
        platform: String,
    ) {
        {
            let mut inner = self.lock();
            let now = now_iso();
            inner.pending = None;
            inner.active = Some(ActiveTablet {
                conn_id,
                tx,
                device_name,
                platform,
                connected_at: now.clone(),
                last_heartbeat: Instant::now(),
                last_heartbeat_at: now,
            });
        }
        self.emit_status();
    }

    pub fn touch(&self, conn_id: u64) {
        let mut inner = self.lock();
        if let Some(active) = inner.active.as_mut() {
            if active.conn_id == conn_id {
                active.last_heartbeat = Instant::now();
                active.last_heartbeat_at = now_iso();
            }
        }
    }

    /// Czy połączenie jest nieaktywne (lub zostało zastąpione przez inne).
    pub fn is_idle(&self, conn_id: u64, timeout: Duration) -> bool {
        let inner = self.lock();
        match &inner.active {
            Some(active) if active.conn_id == conn_id => active.last_heartbeat.elapsed() >= timeout,
            _ => true,
        }
    }

    pub fn unregister(&self, conn_id: u64) {
        let changed = {
            let mut inner = self.lock();
            let matches = inner.active.as_ref().is_some_and(|a| a.conn_id == conn_id);
            if matches {
                inner.active = None;
                inner.pending = None;
                true
            } else {
                false
            }
        };
        if changed {
            self.emit_status();
        }
    }

    /// Wysyła SIGNATURE_REQUEST do połączonego tabletu i zapamiętuje oczekujące żądanie.
    pub fn request_signature(
        &self,
        ctx: &ServerContext,
        record_id: &str,
        column_id: &str,
    ) -> Result<PendingRequestInfo, String> {
        let columns = ctx.db.list_columns()?;
        let Some(column) = columns.iter().find(|c| c.id == column_id) else {
            return Err("Nie znaleziono wybranej kolumny.".into());
        };
        if column.col_type != ColumnType::Signature {
            return Err("Wybrana kolumna nie jest kolumną podpisu.".into());
        }
        let record = ctx.db.get_record(record_id)?;
        let (title, subtitle) = build_signature_context(&record, &columns, column);
        let info = PendingRequestInfo {
            request_id: uuid::Uuid::new_v4().to_string(),
            record_id: record_id.to_string(),
            column_id: column_id.to_string(),
            title,
            subtitle,
            created_at: now_iso(),
        };
        let payload = SignatureRequestPayload {
            request_id: info.request_id.clone(),
            record_id: info.record_id.clone(),
            column_id: info.column_id.clone(),
            title: info.title.clone(),
            subtitle: info.subtitle.clone(),
        };
        let status = {
            let mut inner = self.lock();
            let Some(active) = inner.active.as_ref() else {
                return Err("Tablet nie jest połączony. Zeskanuj kod QR w aplikacji na tablecie, aby połączyć urządzenie.".into());
            };
            if inner.pending.is_some() {
                return Err("Trwa już oczekiwanie na podpis. Poczekaj na tablet lub anuluj bieżące żądanie.".into());
            }
            if active
                .tx
                .send(DesktopToTablet::signature_request(payload))
                .is_err()
            {
                return Err(
                    "Nie udało się wysłać żądania do tabletu (połączenie zostało przerwane)."
                        .into(),
                );
            }
            inner.pending = Some(info.clone());
            Self::status_locked(&inner)
        };
        self.emit(HubEvent::Status(status));
        Ok(info)
    }

    /// Anuluje oczekujące żądanie (opcjonalnie tylko o wskazanym request_id) i powiadamia tablet.
    pub fn cancel_pending(&self, request_id: Option<&str>) -> Result<bool, String> {
        let removed = {
            let mut inner = self.lock();
            let matches = match (&inner.pending, request_id) {
                (Some(pending), Some(id)) => pending.request_id == id,
                (Some(_), None) => true,
                (None, _) => false,
            };
            if !matches {
                return Ok(false);
            }
            let pending = inner.pending.take().expect("sprawdzone wyżej");
            if let Some(active) = inner.active.as_ref() {
                let _ = active.tx.send(DesktopToTablet::signature_cancel(
                    pending.request_id.clone(),
                ));
            }
            pending
        };
        let _ = removed;
        self.emit_status();
        Ok(true)
    }

    /// Tablet anulował żądanie (SIGNATURE_CANCELLED).
    pub fn accept_cancelled(&self, conn_id: u64, request_id: &str) -> bool {
        let removed = {
            let mut inner = self.lock();
            let active_matches = inner.active.as_ref().is_some_and(|a| a.conn_id == conn_id);
            let pending_matches = inner
                .pending
                .as_ref()
                .is_some_and(|p| p.request_id == request_id);
            if active_matches && pending_matches {
                inner.pending = None;
                true
            } else {
                false
            }
        };
        if removed {
            self.emit_status();
        }
        removed
    }

    fn complete_pending(&self, request_id: &str) -> Option<PendingRequestInfo> {
        let removed = {
            let mut inner = self.lock();
            if inner
                .pending
                .as_ref()
                .is_some_and(|p| p.request_id == request_id)
            {
                inner.pending.take()
            } else {
                None
            }
        };
        if removed.is_some() {
            self.emit_status();
        }
        removed
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_string()
    } else {
        let mut out: String = value.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn build_signature_context(
    record: &Record,
    columns: &[Column],
    signature_column: &Column,
) -> (String, String) {
    let mut name_parts: Vec<String> = Vec::new();
    let mut details: Vec<String> = Vec::new();
    for col in columns {
        if col.id == signature_column.id || col.col_type == ColumnType::Signature {
            continue;
        }
        let value = display_value(col, &record.values).trim().to_string();
        if value.is_empty() {
            continue;
        }
        if col.col_type == ColumnType::Text && name_parts.len() < 2 {
            name_parts.push(value);
        } else {
            details.push(format!("{}: {}", col.label, value));
        }
    }
    let title = if name_parts.is_empty() {
        format!("Podpis: {}", signature_column.label)
    } else {
        format!("Podpis dla: {}", name_parts.join(" "))
    };
    let subtitle = details.join(" · ");
    (truncate_chars(&title, 200), truncate_chars(&subtitle, 500))
}

/// Zapisuje podpis z SIGNATURE_SUBMITTED i zwraca potwierdzenie SIGNATURE_ACK.
fn process_signature_submitted(
    ctx: &ServerContext,
    conn_id: u64,
    payload: SignatureSubmittedPayload,
) -> SignatureAckPayload {
    let request_id = payload.request_id.clone();
    let pending = {
        let inner = ctx.hub.lock();
        let active_ok = inner.active.as_ref().is_some_and(|a| a.conn_id == conn_id);
        match (&inner.pending, active_ok) {
            (Some(p), true) if p.request_id == request_id => Some(p.clone()),
            _ => None,
        }
    };
    let Some(pending) = pending else {
        return SignatureAckPayload::error(
            request_id,
            "Brak oczekującego żądania podpisu o podanym request_id.",
        );
    };

    let signed_at = match chrono::DateTime::parse_from_rfc3339(&payload.signed_at) {
        Ok(dt) => dt
            .with_timezone(&Utc)
            .to_rfc3339_opts(SecondsFormat::Secs, true),
        Err(_) => {
            return SignatureAckPayload::error(
                request_id,
                "Nieprawidłowy format czasu signed_at (wymagany RFC 3339).",
            );
        }
    };
    if payload.width == 0 || payload.height == 0 || payload.width > 4096 || payload.height > 4096 {
        return SignatureAckPayload::error(
            request_id,
            "Nieprawidłowy obraz PNG: nieprawidłowe wymiary obrazu.",
        );
    }
    let bytes =
        match base64::engine::general_purpose::STANDARD.decode(payload.image_png_base64.trim()) {
            Ok(bytes) => bytes,
            Err(_) => {
                return SignatureAckPayload::error(
                    request_id,
                    "Nieprawidłowy obraz PNG: nieprawidłowe kodowanie Base64.",
                )
            }
        };
    if bytes.len() > MAX_PNG_BYTES {
        return SignatureAckPayload::error(
            request_id,
            "Nieprawidłowy obraz PNG: obraz przekracza limit rozmiaru.",
        );
    }
    if let Err(err) = validate_png(&bytes, payload.width, payload.height) {
        return SignatureAckPayload::error(request_id, err);
    }
    if let Err(err) =
        ctx.db
            .save_signature(&pending.record_id, &pending.column_id, &bytes, &signed_at)
    {
        return SignatureAckPayload::error(request_id, format!("Nie można zapisać podpisu: {err}"));
    }
    ctx.hub.complete_pending(&pending.request_id);
    ctx.hub.emit(HubEvent::SignatureSaved {
        request_id: pending.request_id.clone(),
        record_id: pending.record_id.clone(),
        column_id: pending.column_id.clone(),
        signed_at,
    });
    SignatureAckPayload::ok(pending.request_id)
}

/// Router Axum: WebSocket `/ws` oraz `/health`.
pub fn router(ctx: ServerContext) -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .route("/health", get(health_handler))
        .with_state(ctx)
}

async fn health_handler() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "protocol_version": PROTOCOL_VERSION }))
}

/// Domyślny zakres portów serwera LAN.
pub const DEFAULT_PORT_START: u16 = 8765;
pub const DEFAULT_PORT_END: u16 = 8775;

/// Rezerwuje pierwszy wolny port z zakresu 8765–8775 na wszystkich interfejsach.
pub fn bind_lan_listener() -> Result<std::net::TcpListener, String> {
    for port in DEFAULT_PORT_START..=DEFAULT_PORT_END {
        // Najpierw sprawdź loopback: na Windows inne usługi (np. lokalne serwery deweloperskie)
        // mogą trzymać 127.0.0.1:port, a bind na 0.0.0.0 mimo to się udaje.
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
            continue;
        }
        if let Ok(listener) = std::net::TcpListener::bind(("0.0.0.0", port)) {
            listener
                .set_nonblocking(true)
                .map_err(|e| format!("Nie udało się skonfigurować gniazda serwera LAN: {e}"))?;
            return Ok(listener);
        }
    }
    Err(format!(
        "Nie udało się uruchomić serwera LAN — porty {DEFAULT_PORT_START}–{DEFAULT_PORT_END} są zajęte."
    ))
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    headers: HeaderMap,
    State(ctx): State<ServerContext>,
) -> Response {
    // Tablety to natywni klienci: przeglądarka (nagłówek Origin) nie ma tu czego szukać,
    // a to blokuje nadużycie skradzionego tokenu przez stronę WWW w sieci lokalnej.
    if headers.contains_key("origin") {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    if !is_allowed_peer(peer.ip()) {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    ws.max_message_size(MAX_FRAME_BYTES)
        .max_frame_size(MAX_FRAME_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, ctx))
}

/// Czy adres zdalny należy do zaufanej sieci lokalnej (loopback / prywatne / link-local).
pub fn is_allowed_peer(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        std::net::IpAddr::V6(v6) => v6.is_loopback(),
    }
}

async fn handle_socket(socket: WebSocket, ctx: ServerContext) {
    let (mut sink, mut stream) = socket.split();
    let (tx_out, mut rx_out) = mpsc::unbounded_channel::<DesktopToTablet>();
    let writer = tokio::spawn(async move {
        while let Some(message) = rx_out.recv().await {
            let Ok(text) = serde_json::to_string(&message) else {
                continue;
            };
            if sink.send(Message::Text(text.into())).await.is_err() {
                break;
            }
        }
        let _ = sink.send(Message::Close(None)).await;
        let _ = sink.flush().await;
    });

    // --- Autoryzacja (limit czasu) ---
    let auth_result: Result<AuthPayload, (bool, String)> =
        tokio::time::timeout(ctx.config.auth_timeout, async {
            loop {
                match stream.next().await {
                    Some(Ok(Message::Text(text))) => {
                        if text.len() > MAX_FRAME_BYTES {
                            return Err((false, "Ramka przekracza limit 2 MiB.".to_string()));
                        }
                        return match serde_json::from_str::<TabletToDesktop>(&text) {
                            Ok(TabletToDesktop::Auth(payload)) => Ok(payload),
                            Ok(_) => Err((
                                false,
                                "Przed autoryzacją dozwolona jest wyłącznie wiadomość AUTH."
                                    .to_string(),
                            )),
                            Err(err) => Err((false, format!("Nieprawidłowa wiadomość: {err}"))),
                        };
                    }
                    Some(Ok(Message::Close(_))) | None => {
                        return Err((false, "Połączenie zamknięte przed autoryzacją.".to_string()))
                    }
                    Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => continue,
                    Some(Ok(Message::Binary(_))) => {
                        return Err((false, "Wiadomości binarne nie są obsługiwane.".to_string()))
                    }
                    Some(Err(_)) => {
                        return Err((false, "Błąd połączenia przed autoryzacją.".to_string()))
                    }
                }
            }
        })
        .await
        .unwrap_or_else(|_| Err((false, "Przekroczono czas oczekiwania na AUTH.".to_string())));

    let payload = match auth_result {
        Ok(payload) => payload,
        Err((_, message)) => {
            let _ = tx_out.send(DesktopToTablet::auth_error("malformed_message", message));
            drop(tx_out);
            let _ = writer.await;
            return;
        }
    };

    if !crate::protocol::tokens_match(&payload.token, &ctx.token) {
        let _ = tx_out.send(DesktopToTablet::auth_error(
            "invalid_token",
            "Nieprawidłowy token parowania.",
        ));
        // Spowolnienie prób zgadywania tokenu.
        tokio::time::sleep(std::time::Duration::from_millis(750)).await;
        drop(tx_out);
        let _ = writer.await;
        return;
    }
    let device_name: String = payload.device_name.trim().chars().take(80).collect();
    if device_name.is_empty() {
        let _ = tx_out.send(DesktopToTablet::auth_error(
            "malformed_message",
            "Nazwa urządzenia nie może być pusta.",
        ));
        drop(tx_out);
        let _ = writer.await;
        return;
    }

    let conn_id = ctx.hub.next_conn_id();
    let _ = tx_out.send(DesktopToTablet::auth_ok(ctx.host_name.clone()));
    ctx.hub.register(
        conn_id,
        tx_out.clone(),
        device_name,
        payload.platform.as_str().to_string(),
    );

    // --- Pętla uwierzytelnionego połączenia ---
    let mut ping_interval = tokio::time::interval(ctx.config.ping_interval);
    ping_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ping_interval.tick().await;

    loop {
        tokio::select! {
            frame = stream.next() => {
                match frame {
                    Some(Ok(Message::Text(text))) => {
                        if text.len() > MAX_FRAME_BYTES {
                            break;
                        }
                        match serde_json::from_str::<TabletToDesktop>(&text) {
                            Ok(TabletToDesktop::Ping) => {
                                ctx.hub.touch(conn_id);
                                let _ = tx_out.send(DesktopToTablet::Pong);
                            }
                            Ok(TabletToDesktop::Pong) => {
                                ctx.hub.touch(conn_id);
                            }
                            Ok(TabletToDesktop::SignatureSubmitted(payload)) => {
                                ctx.hub.touch(conn_id);
                                let ack = process_signature_submitted(&ctx, conn_id, payload);
                                let _ = tx_out.send(DesktopToTablet::signature_ack(ack));
                            }
                            Ok(TabletToDesktop::SignatureCancelled(payload)) => {
                                ctx.hub.touch(conn_id);
                                ctx.hub.accept_cancelled(conn_id, &payload.request_id);
                            }
                            Ok(TabletToDesktop::Auth(_)) => {
                                let _ = tx_out.send(DesktopToTablet::auth_error("unauthorized", "Połączenie jest już autoryzowane."));
                                break;
                            }
                            Err(err) => {
                                let _ = tx_out.send(DesktopToTablet::auth_error("malformed_message", format!("Nieprawidłowa wiadomość: {err}")));
                                break;
                            }
                        }
                    }
                    Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {
                        ctx.hub.touch(conn_id);
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    Some(Ok(Message::Binary(_))) => break,
                    Some(Err(_)) => break,
                }
            }
            _ = ping_interval.tick() => {
                if ctx.hub.is_idle(conn_id, ctx.config.idle_timeout) {
                    break;
                }
                if tx_out.send(DesktopToTablet::Ping).is_err() {
                    break;
                }
            }
        }
    }

    ctx.hub.unregister(conn_id);
    drop(tx_out);
    let _ = writer.await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::default_columns;
    use crate::protocol::{AckStatus, Platform};
    use futures_util::{SinkExt, StreamExt};
    use serde_json::{json, Map};
    use std::time::Duration;
    use tokio_tungstenite::tungstenite::Message as TMsg;
    use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

    type TestWs = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

    fn test_png(width: u32, height: u32) -> Vec<u8> {
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let idx = ((y * width + x) * 4) as usize;
                if x > width / 4 && x < width * 3 / 4 && (y == height / 2 || y == height / 2 + 1) {
                    pixels[idx] = 25;
                    pixels[idx + 1] = 35;
                    pixels[idx + 2] = 70;
                    pixels[idx + 3] = 255;
                }
            }
        }
        let mut out = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut out, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&pixels).unwrap();
        }
        out
    }

    fn test_ctx(db: Db, config: HubConfig) -> ServerContext {
        let token = db.session_token().unwrap();
        ServerContext {
            db,
            hub: Hub::new(),
            host_name: "BIURO-PC".into(),
            token,
            config,
        }
    }

    async fn spawn_server(ctx: ServerContext) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let app = router(ctx);
        tokio::spawn(async move {
            let _ = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
            )
            .await;
        });
        format!("ws://127.0.0.1:{port}/ws")
    }

    async fn send_json(ws: &mut TestWs, value: &impl serde::Serialize) {
        let text = serde_json::to_string(value).unwrap();
        ws.send(TMsg::Text(text.into())).await.unwrap();
    }

    async fn recv_msg(ws: &mut TestWs) -> DesktopToTablet {
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let next = tokio::time::timeout_at(deadline, ws.next())
                .await
                .expect("timeout oczekiwania na wiadomość");
            match next {
                Some(Ok(TMsg::Text(text))) => {
                    let parsed: DesktopToTablet =
                        serde_json::from_str(text.as_str()).expect("poprawny JSON od desktopu");
                    if matches!(parsed, DesktopToTablet::Ping) {
                        send_json(ws, &json!({"type": "PONG"})).await;
                        continue;
                    }
                    return parsed;
                }
                Some(Ok(TMsg::Close(_))) | None => {
                    panic!("połączenie zamknięte przed oczekiwaną wiadomością")
                }
                Some(Ok(_)) => continue,
                Some(Err(err)) => panic!("błąd WebSocket: {err}"),
            }
        }
    }

    async fn connect_and_auth(url: &str, token: &str) -> TestWs {
        let (mut ws, _) = connect_async(url).await.expect("połączenie WS");
        send_json(
            &mut ws,
            &json!({"type": "AUTH", "token": token, "device_name": "Tablet recepcji", "platform": "android"}),
        )
        .await;
        match recv_msg(&mut ws).await {
            DesktopToTablet::AuthOk { payload } => {
                assert_eq!(payload.protocol_version, 1);
                assert_eq!(payload.host_name, "BIURO-PC");
            }
            other => panic!("oczekiwano AUTH_OK, otrzymano {other:?}"),
        }
        ws
    }

    fn wait_status<F: Fn(&TabletStatus) -> bool>(ctx: &ServerContext, predicate: F) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if predicate(&ctx.hub.status()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        panic!(
            "warunek statusu nie został spełniony: {:?}",
            ctx.hub.status()
        );
    }

    #[test]
    fn request_without_tablet_returns_polish_error() {
        let db = Db::open_in_memory().unwrap();
        let ctx = test_ctx(db, HubConfig::default());
        let rec = ctx.db.create_record(None, false).unwrap();
        let err = ctx
            .hub
            .request_signature(&ctx, &rec.id, "podpis")
            .unwrap_err();
        assert!(
            err.contains("Tablet nie jest połączony"),
            "nieoczekiwany błąd: {err}"
        );
        assert!(ctx
            .hub
            .request_signature(&ctx, &rec.id, "imie")
            .unwrap_err()
            .contains("kolumną podpisu"));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn auth_rejects_invalid_token_and_closes() {
        let db = Db::open_in_memory().unwrap();
        let ctx = test_ctx(db, HubConfig::default());
        let url = spawn_server(ctx.clone()).await;
        let (mut ws, _) = connect_async(&url).await.unwrap();
        send_json(&mut ws, &json!({"type": "AUTH", "token": "zly-token", "device_name": "X", "platform": "android"})).await;
        match recv_msg(&mut ws).await {
            DesktopToTablet::AuthError { payload } => {
                assert_eq!(payload.code, "invalid_token");
                assert!(payload.message.contains("token"));
            }
            other => panic!("oczekiwano AUTH_ERROR, otrzymano {other:?}"),
        }
        // Serwer zamyka połączenie po błędnej autoryzacji.
        let closed = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                match ws.next().await {
                    None | Some(Ok(TMsg::Close(_))) | Some(Err(_)) => break true,
                    Some(Ok(_)) => continue,
                }
            }
        })
        .await
        .unwrap_or(false);
        assert!(closed, "połączenie powinno zostać zamknięte");
        assert!(!ctx.hub.status().connected);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn non_auth_message_before_auth_is_rejected() {
        let db = Db::open_in_memory().unwrap();
        let ctx = test_ctx(db, HubConfig::default());
        let url = spawn_server(ctx.clone()).await;
        let (mut ws, _) = connect_async(&url).await.unwrap();
        send_json(&mut ws, &json!({"type": "PING"})).await;
        match recv_msg(&mut ws).await {
            DesktopToTablet::AuthError { payload } => assert_eq!(payload.code, "malformed_message"),
            other => panic!("oczekiwano AUTH_ERROR, otrzymano {other:?}"),
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn full_signature_flow_request_submit_ack_and_save() {
        let db = Db::open_in_memory().unwrap();
        let ctx = test_ctx(db, HubConfig::default());
        let mut values = Map::new();
        values.insert("imie".into(), json!("Jan"));
        values.insert("nazwisko".into(), json!("Kowalski"));
        values.insert("ile".into(), json!(2));
        let rec = ctx.db.create_record(Some(values), false).unwrap();
        let url = spawn_server(ctx.clone()).await;
        let mut events = ctx.hub.subscribe();
        let mut ws = connect_and_auth(&url, &ctx.token).await;
        wait_status(&ctx, |s| {
            s.connected && s.device_name.as_deref() == Some("Tablet recepcji")
        });

        let info = ctx.hub.request_signature(&ctx, &rec.id, "podpis").unwrap();
        assert_eq!(info.title, "Podpis dla: Jan Kowalski");
        assert_eq!(info.subtitle, "Ile: 2");
        match recv_msg(&mut ws).await {
            DesktopToTablet::SignatureRequest { payload } => {
                assert_eq!(payload.request_id, info.request_id);
                assert_eq!(payload.record_id, rec.id);
                assert_eq!(payload.column_id, "podpis");
                assert_eq!(payload.title, "Podpis dla: Jan Kowalski");
                assert_eq!(payload.subtitle, "Ile: 2");
            }
            other => panic!("oczekiwano SIGNATURE_REQUEST, otrzymano {other:?}"),
        }
        // Drugie równoległe żądanie jest odrzucane.
        assert!(ctx
            .hub
            .request_signature(&ctx, &rec.id, "podpis")
            .unwrap_err()
            .contains("Trwa już oczekiwanie"));
        assert!(ctx.hub.status().pending_request.is_some());

        let png = test_png(64, 24);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        send_json(
            &mut ws,
            &json!({
                "type": "SIGNATURE_SUBMITTED",
                "request_id": info.request_id,
                "image_png_base64": b64,
                "width": 64,
                "height": 24,
                "signed_at": "2026-12-19T14:30:00+01:00"
            }),
        )
        .await;
        match recv_msg(&mut ws).await {
            DesktopToTablet::SignatureAck { payload } => {
                assert_eq!(payload.request_id, info.request_id);
                assert_eq!(payload.status, AckStatus::Ok);
                assert!(payload.message.is_none());
            }
            other => panic!("oczekiwano SIGNATURE_ACK, otrzymano {other:?}"),
        }
        // Zapis w SQLite i znormalizowany czas UTC.
        let loaded = ctx.db.get_record(&rec.id).unwrap();
        let sig = loaded.signatures.get("podpis").expect("podpis zapisany");
        assert_eq!(sig.signed_at, "2026-12-19T13:30:00Z");
        assert_eq!(
            ctx.db.signature_blob(&rec.id, "podpis").unwrap().unwrap(),
            png
        );
        assert!(ctx.hub.status().pending_request.is_none());
        // Zdarzenie SignatureSaved trafiło do subskrybentów (mostek do UI).
        let saved_event = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                match events.recv().await {
                    Ok(HubEvent::SignatureSaved {
                        request_id,
                        record_id,
                        column_id,
                        ..
                    }) => {
                        assert_eq!(request_id, info.request_id);
                        assert_eq!(record_id, rec.id);
                        assert_eq!(column_id, "podpis");
                        return true;
                    }
                    Ok(_) => continue,
                    Err(_) => return false,
                }
            }
        })
        .await
        .unwrap_or(false);
        assert!(saved_event, "brak zdarzenia SignatureSaved");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn invalid_png_gets_error_ack_and_keeps_pending() {
        let db = Db::open_in_memory().unwrap();
        let ctx = test_ctx(db, HubConfig::default());
        let rec = ctx.db.create_record(None, false).unwrap();
        let url = spawn_server(ctx.clone()).await;
        let mut ws = connect_and_auth(&url, &ctx.token).await;
        wait_status(&ctx, |s| s.connected);
        let info = ctx.hub.request_signature(&ctx, &rec.id, "podpis").unwrap();
        let _ = recv_msg(&mut ws).await;

        // Zły nagłówek PNG.
        send_json(
            &mut ws,
            &json!({
                "type": "SIGNATURE_SUBMITTED", "request_id": info.request_id,
                "image_png_base64": base64::engine::general_purpose::STANDARD.encode(b"to nie png"),
                "width": 10, "height": 10, "signed_at": "2026-12-19T14:30:00Z"
            }),
        )
        .await;
        match recv_msg(&mut ws).await {
            DesktopToTablet::SignatureAck { payload } => {
                assert_eq!(payload.status, AckStatus::Error);
                assert!(payload.message.unwrap().contains("brak nagłówka PNG"));
            }
            other => panic!("oczekiwano SIGNATURE_ACK, otrzymano {other:?}"),
        }
        assert!(
            ctx.hub.status().pending_request.is_some(),
            "żądanie powinno pozostać aktywne"
        );

        // Niezgodne wymiary.
        let png = test_png(32, 16);
        send_json(
            &mut ws,
            &json!({
                "type": "SIGNATURE_SUBMITTED", "request_id": info.request_id,
                "image_png_base64": base64::engine::general_purpose::STANDARD.encode(&png),
                "width": 64, "height": 16, "signed_at": "2026-12-19T14:30:00Z"
            }),
        )
        .await;
        match recv_msg(&mut ws).await {
            DesktopToTablet::SignatureAck { payload } => {
                assert_eq!(payload.status, AckStatus::Error);
                assert!(payload.message.unwrap().contains("wymiary"));
            }
            other => panic!("oczekiwano SIGNATURE_ACK, otrzymano {other:?}"),
        }
        // Nieznany request_id.
        send_json(
            &mut ws,
            &json!({
                "type": "SIGNATURE_SUBMITTED", "request_id": "obcy",
                "image_png_base64": base64::engine::general_purpose::STANDARD.encode(&png),
                "width": 32, "height": 16, "signed_at": "2026-12-19T14:30:00Z"
            }),
        )
        .await;
        match recv_msg(&mut ws).await {
            DesktopToTablet::SignatureAck { payload } => {
                assert_eq!(payload.status, AckStatus::Error)
            }
            other => panic!("oczekiwano SIGNATURE_ACK, otrzymano {other:?}"),
        }
        assert!(ctx.db.get_record(&rec.id).unwrap().signatures.is_empty());

        // Poprawny PNG kończy sprawę.
        send_json(
            &mut ws,
            &json!({
                "type": "SIGNATURE_SUBMITTED", "request_id": info.request_id,
                "image_png_base64": base64::engine::general_purpose::STANDARD.encode(&png),
                "width": 32, "height": 16, "signed_at": "2026-12-19T14:30:00Z"
            }),
        )
        .await;
        match recv_msg(&mut ws).await {
            DesktopToTablet::SignatureAck { payload } => assert_eq!(payload.status, AckStatus::Ok),
            other => panic!("oczekiwano SIGNATURE_ACK, otrzymano {other:?}"),
        }
        assert!(ctx
            .db
            .get_record(&rec.id)
            .unwrap()
            .signatures
            .contains_key("podpis"));
    }

    #[test]
    fn allowed_peers_are_private_or_loopback() {
        assert!(is_allowed_peer("127.0.0.1".parse().unwrap()));
        assert!(is_allowed_peer("192.168.1.5".parse().unwrap()));
        assert!(is_allowed_peer("10.0.0.2".parse().unwrap()));
        assert!(is_allowed_peer("::1".parse().unwrap()));
        assert!(!is_allowed_peer("8.8.8.8".parse().unwrap()));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn origin_header_is_rejected() {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let db = Db::open_in_memory().unwrap();
        let ctx = test_ctx(db, HubConfig::default());
        let url = spawn_server(ctx).await;
        let mut request = url.into_client_request().unwrap();
        request
            .headers_mut()
            .insert("origin", "http://evil.local".parse().unwrap());
        let result = connect_async(request).await;
        assert!(
            result.is_err(),
            "połączenie z nagłówkiem Origin powinno zostać odrzucone"
        );
    }

    #[test]
    fn bind_lan_listener_skips_port_taken_on_loopback() {
        let blocker = match std::net::TcpListener::bind(("127.0.0.1", DEFAULT_PORT_START)) {
            Ok(listener) => listener,
            Err(_) => return, // port już zajęty przez inną usługę systemową
        };
        let listener = bind_lan_listener().expect("powinien znaleźć wolny port");
        let port = listener.local_addr().unwrap().port();
        assert_ne!(
            port, DEFAULT_PORT_START,
            "port zajęty na loopbacku musi zostać pominięty"
        );
        assert!((DEFAULT_PORT_START..=DEFAULT_PORT_END).contains(&port));
        drop(blocker);
        drop(listener);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn tablet_cancel_host_cancel_and_disconnect_clear_pending() {
        let db = Db::open_in_memory().unwrap();
        let ctx = test_ctx(db, HubConfig::default());
        let rec = ctx.db.create_record(None, false).unwrap();
        let url = spawn_server(ctx.clone()).await;
        let mut ws = connect_and_auth(&url, &ctx.token).await;
        wait_status(&ctx, |s| s.connected);

        // 1) Anulowanie przez tablet.
        let info = ctx.hub.request_signature(&ctx, &rec.id, "podpis").unwrap();
        let _ = recv_msg(&mut ws).await;
        send_json(
            &mut ws,
            &json!({"type": "SIGNATURE_CANCELLED", "request_id": info.request_id}),
        )
        .await;
        wait_status(&ctx, |s| s.pending_request.is_none());
        assert!(ctx.hub.status().connected);

        // 2) Anulowanie przez desktop (SIGNATURE_CANCEL_BY_HOST).
        let info = ctx.hub.request_signature(&ctx, &rec.id, "podpis").unwrap();
        let _ = recv_msg(&mut ws).await;
        assert!(ctx.hub.cancel_pending(Some(&info.request_id)).unwrap());
        match recv_msg(&mut ws).await {
            DesktopToTablet::SignatureCancelByHost { payload } => {
                assert_eq!(payload.request_id, info.request_id)
            }
            other => panic!("oczekiwano SIGNATURE_CANCEL_BY_HOST, otrzymano {other:?}"),
        }
        assert!(ctx.hub.status().pending_request.is_none());
        assert!(!ctx.hub.cancel_pending(Some("nieistnieje")).unwrap());

        // 3) Rozłączenie tabletu anuluje pending.
        let _info = ctx.hub.request_signature(&ctx, &rec.id, "podpis").unwrap();
        let _ = recv_msg(&mut ws).await;
        ws.close(None).await.unwrap();
        wait_status(&ctx, |s| !s.connected && s.pending_request.is_none());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn heartbeat_ping_pong_and_idle_timeout_disconnect() {
        let db = Db::open_in_memory().unwrap();
        let config = HubConfig {
            ping_interval: Duration::from_millis(40),
            idle_timeout: Duration::from_millis(160),
            auth_timeout: Duration::from_secs(2),
        };
        let ctx = test_ctx(db, config);
        let url = spawn_server(ctx.clone()).await;
        let mut ws = connect_and_auth(&url, &ctx.token).await;
        wait_status(&ctx, |s| s.connected);

        // Tablet wysyła PING i dostaje PONG.
        send_json(&mut ws, &json!({"type": "PING"})).await;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        let mut got_pong = false;
        while !got_pong {
            match tokio::time::timeout_at(deadline, ws.next())
                .await
                .expect("timeout na PONG")
            {
                Some(Ok(TMsg::Text(text))) => {
                    if let Ok(DesktopToTablet::Pong) =
                        serde_json::from_str::<DesktopToTablet>(text.as_str())
                    {
                        got_pong = true;
                    }
                }
                Some(Ok(_)) => continue,
                other => panic!("nieoczekiwane zdarzenie WS: {other:?}"),
            }
        }

        // Brak jakichkolwiek ramek od tabletu przez idle_timeout => rozłączenie.
        let disconnected = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                if !ctx.hub.status().connected {
                    break true;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .unwrap_or(false);
        assert!(disconnected, "serwer powinien rozłączyć bezczynny tablet");
    }

    #[test]
    fn signature_context_uses_polish_diacritics() {
        let db = Db::open_in_memory().unwrap();
        let columns = default_columns();
        let mut values = Map::new();
        values.insert("imie".into(), json!("Łucja"));
        values.insert("nazwisko".into(), json!("Żółć-Gęślą"));
        values.insert("ile".into(), json!(3));
        values.insert("kiedy".into(), json!("2026-12-19"));
        let rec = Record {
            id: "r1".into(),
            values,
            signatures: Default::default(),
            done: false,
            created_at: String::new(),
            updated_at: String::new(),
        };
        let sig_col = columns.iter().find(|c| c.id == "podpis").unwrap();
        let (title, subtitle) = build_signature_context(&rec, &columns, sig_col);
        assert_eq!(title, "Podpis dla: Łucja Żółć-Gęślą");
        assert_eq!(subtitle, "Ile: 3 · Kiedy: 2026-12-19");
        let _ = db;
    }

    #[test]
    fn platform_serialization_matches_schema() {
        assert_eq!(
            serde_json::to_string(&Platform::Android).unwrap(),
            "\"android\""
        );
        assert_eq!(serde_json::to_string(&Platform::Ios).unwrap(), "\"ios\"");
        let parsed: TabletToDesktop = serde_json::from_value(json!({"type":"PING"})).unwrap();
        assert_eq!(parsed, TabletToDesktop::Ping);
        let parsed: DesktopToTablet = serde_json::from_value(json!({"type":"PONG"})).unwrap();
        assert_eq!(parsed, DesktopToTablet::Pong);
    }
}
