//! Kontrakt protokołu WebSocket v1 (lustrzany wobec `protocol/schema.json`).

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;
/// Maksymalny rozmiar ramki WebSocket: 2 MiB.
pub const MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;
/// Maksymalny rozmiar zdekodowanego PNG podpisu.
pub const MAX_PNG_BYTES: usize = 1_500_000;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Android,
    Ios,
    Other,
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Android => "android",
            Platform::Ios => "ios",
            Platform::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuthPayload {
    pub token: String,
    pub device_name: String,
    pub platform: Platform,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuthOkPayload {
    pub host_name: String,
    pub protocol_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuthErrorPayload {
    pub code: String,
    pub message: String,
}

impl AuthErrorPayload {
    pub fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignatureRequestPayload {
    pub request_id: String,
    pub record_id: String,
    pub column_id: String,
    pub title: String,
    pub subtitle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignatureCancelByHostPayload {
    pub request_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignatureSubmittedPayload {
    pub request_id: String,
    pub image_png_base64: String,
    pub width: u32,
    pub height: u32,
    pub signed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignatureCancelledPayload {
    pub request_id: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AckStatus {
    Ok,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SignatureAckPayload {
    pub request_id: String,
    pub status: AckStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl SignatureAckPayload {
    pub fn ok(request_id: impl Into<String>) -> Self {
        Self {
            request_id: request_id.into(),
            status: AckStatus::Ok,
            message: None,
        }
    }

    pub fn error(request_id: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            request_id: request_id.into(),
            status: AckStatus::Error,
            message: Some(message.into()),
        }
    }
}

/// Wiadomości wysyłane przez tablet do desktopu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum TabletToDesktop {
    #[serde(rename = "AUTH")]
    Auth(AuthPayload),
    #[serde(rename = "PING")]
    Ping,
    #[serde(rename = "PONG")]
    Pong,
    #[serde(rename = "SIGNATURE_SUBMITTED")]
    SignatureSubmitted(SignatureSubmittedPayload),
    #[serde(rename = "SIGNATURE_CANCELLED")]
    SignatureCancelled(SignatureCancelledPayload),
}

/// Wiadomości wysyłane przez desktop do tabletu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type")]
pub enum DesktopToTablet {
    #[serde(rename = "AUTH_OK")]
    AuthOk {
        #[serde(flatten)]
        payload: AuthOkPayload,
    },
    #[serde(rename = "AUTH_ERROR")]
    AuthError {
        #[serde(flatten)]
        payload: AuthErrorPayload,
    },
    #[serde(rename = "PING")]
    Ping,
    #[serde(rename = "PONG")]
    Pong,
    #[serde(rename = "SIGNATURE_REQUEST")]
    SignatureRequest {
        #[serde(flatten)]
        payload: SignatureRequestPayload,
    },
    #[serde(rename = "SIGNATURE_CANCEL_BY_HOST")]
    SignatureCancelByHost {
        #[serde(flatten)]
        payload: SignatureCancelByHostPayload,
    },
    #[serde(rename = "SIGNATURE_ACK")]
    SignatureAck {
        #[serde(flatten)]
        payload: SignatureAckPayload,
    },
}

impl DesktopToTablet {
    pub fn auth_ok(host_name: impl Into<String>) -> Self {
        DesktopToTablet::AuthOk {
            payload: AuthOkPayload {
                host_name: host_name.into(),
                protocol_version: PROTOCOL_VERSION,
            },
        }
    }

    pub fn auth_error(code: &str, message: impl Into<String>) -> Self {
        DesktopToTablet::AuthError {
            payload: AuthErrorPayload::new(code, message),
        }
    }

    pub fn signature_request(payload: SignatureRequestPayload) -> Self {
        DesktopToTablet::SignatureRequest { payload }
    }

    pub fn signature_cancel(request_id: impl Into<String>) -> Self {
        DesktopToTablet::SignatureCancelByHost {
            payload: SignatureCancelByHostPayload {
                request_id: request_id.into(),
            },
        }
    }

    pub fn signature_ack(payload: SignatureAckPayload) -> Self {
        DesktopToTablet::SignatureAck { payload }
    }
}

/// Porównanie tokenów w czasie niezależnym od treści (długość nie jest sekretem).
pub fn tokens_match(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Sprawdza nagłówek PNG, dekoduje obraz i porównuje wymiary z zadeklarowanymi.
pub fn validate_png(
    bytes: &[u8],
    expected_width: u32,
    expected_height: u32,
) -> Result<(u32, u32), String> {
    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 8 || &bytes[..8] != PNG_SIGNATURE {
        return Err("Nieprawidłowy obraz PNG: brak nagłówka PNG.".to_string());
    }
    if bytes.len() > MAX_PNG_BYTES {
        return Err("Nieprawidłowy obraz PNG: obraz przekracza limit rozmiaru.".to_string());
    }
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("Nieprawidłowy obraz PNG: {e}"))?;
    let (width, height) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err("Nieprawidłowy obraz PNG: nieprawidłowe wymiary obrazu.".to_string());
    }
    if width != expected_width || height != expected_height {
        return Err(format!(
            "Nieprawidłowy obraz PNG: wymiary {width}x{height} nie zgadzają się z zadeklarowanymi {expected_width}x{expected_height}."
        ));
    }
    let buffer_size = reader
        .output_buffer_size()
        .ok_or_else(|| "Nieprawidłowy obraz PNG: obraz jest zbyt duży.".to_string())?;
    let mut buffer = vec![0u8; buffer_size];
    let frame = reader
        .next_frame(&mut buffer)
        .map_err(|e| format!("Nieprawidłowy obraz PNG: {e}"))?;
    if frame.width != width || frame.height != height {
        return Err("Nieprawidłowy obraz PNG: uszkodzone dane obrazu.".to_string());
    }
    Ok((width, height))
}
