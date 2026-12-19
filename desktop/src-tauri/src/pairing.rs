//! Wykrywanie interfejsów LAN, budowa danych parowania i kod QR (SVG).

use serde::Serialize;

/// Interfejs sieciowy IPv4 dostępny dla tabletu.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetworkInterface {
    pub name: String,
    pub ip: String,
    pub recommended: bool,
}

/// Dane parowania prezentowane w UI (QR, adres WS, token, interfejsy).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInfo {
    pub ws_url: String,
    pub token: String,
    pub host_name: String,
    pub port: u16,
    pub selected_ip: String,
    pub interfaces: Vec<NetworkInterface>,
    pub qr_svg: String,
    /// Gotowy JSON do wklejenia/wysłania na tablet: {"ws_url","token","host_name"}.
    pub pairing_json: String,
    pub warning: Option<String>,
}

fn is_private_lan(ip: std::net::Ipv4Addr) -> bool {
    ip.is_private()
        || ip.is_link_local() == false && ip.octets()[0] == 100 && (ip.octets()[1] & 0xc0) == 64
}

/// Lista adresów IPv4 interfejsów (bez loopback i link-local), z rekomendacją aktywnego interfejsu.
pub fn list_interfaces() -> Vec<NetworkInterface> {
    let preferred_ip = local_ip_address::local_ip().ok().and_then(|ip| match ip {
        std::net::IpAddr::V4(v4) => Some(v4),
        _ => None,
    });
    let mut found: Vec<std::net::Ipv4Addr> = Vec::new();
    let mut names: std::collections::HashMap<std::net::Ipv4Addr, String> =
        std::collections::HashMap::new();
    if let Ok(ifaces) = if_addrs::get_if_addrs() {
        for iface in ifaces {
            if let if_addrs::IfAddr::V4(v4) = iface.addr {
                let ip = v4.ip;
                if ip.is_loopback()
                    || ip.is_link_local()
                    || ip.is_unspecified()
                    || ip.is_multicast()
                {
                    continue;
                }
                if !found.contains(&ip) {
                    found.push(ip);
                    names.insert(ip, iface.name);
                }
            }
        }
    }
    if let Some(ip) = preferred_ip {
        if !found.contains(&ip) {
            found.insert(0, ip);
            names.insert(ip, "domyślny".to_string());
        }
    }
    // Kolejność: rekomendowany, potem prywatne LAN, potem pozostałe.
    found.sort_by_key(|ip| {
        let rank = if Some(*ip) == preferred_ip {
            0
        } else if is_private_lan(*ip) {
            1
        } else {
            2
        };
        (rank, *ip)
    });
    found
        .into_iter()
        .map(|ip| NetworkInterface {
            name: names.get(&ip).cloned().unwrap_or_else(|| "LAN".to_string()),
            ip: ip.to_string(),
            recommended: Some(ip) == preferred_ip || (preferred_ip.is_none() && false),
        })
        .collect()
}

/// Wybiera adres IP: jawnie wskazany, zapamiętany lub pierwszy z listy.
pub fn choose_ip(
    interfaces: &[NetworkInterface],
    preferred: Option<&str>,
    saved: Option<&str>,
) -> String {
    if let Some(pref) = preferred {
        if interfaces.iter().any(|i| i.ip == pref) {
            return pref.to_string();
        }
    }
    if let Some(saved_ip) = saved {
        if interfaces.iter().any(|i| i.ip == saved_ip) {
            return saved_ip.to_string();
        }
    }
    if let Some(recommended) = interfaces.iter().find(|i| i.recommended) {
        return recommended.ip.clone();
    }
    interfaces
        .first()
        .map(|i| i.ip.clone())
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

/// Buduje dane parowania i QR dla wskazanego interfejsu.
pub fn build_pairing_info(
    port: u16,
    token: &str,
    host_name: &str,
    preferred_ip: Option<&str>,
    saved_ip: Option<&str>,
) -> Result<PairingInfo, String> {
    let mut interfaces = list_interfaces();
    let mut warning = None;
    if interfaces.is_empty() {
        warning = Some("Brak aktywnego interfejsu sieci LAN. Połącz komputer z siecią Wi-Fi, aby tablet mógł się połączyć.".to_string());
        interfaces.push(NetworkInterface {
            name: "Brak sieci LAN".into(),
            ip: "127.0.0.1".into(),
            recommended: true,
        });
    }
    let selected_ip = choose_ip(&interfaces, preferred_ip, saved_ip);
    if selected_ip == "127.0.0.1" && warning.is_none() {
        warning = Some("Wybrany adres to 127.0.0.1 — tablet nie połączy się z tym adresem. Wybierz interfejs sieci LAN.".to_string());
    }
    let ws_url = format!("ws://{selected_ip}:{port}/ws");
    let pairing_value = serde_json::json!({
        "ws_url": ws_url,
        "token": token,
        "host_name": host_name,
    });
    let pairing_json =
        serde_json::to_string(&pairing_value).map_err(|e| format!("Błąd danych parowania: {e}"))?;
    let code = qrcode::QrCode::new(pairing_json.as_bytes())
        .map_err(|e| format!("Nie udało się wygenerować kodu QR: {e}"))?;
    let qr_svg: String = code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(280, 280)
        .dark_color(qrcode::render::svg::Color("#0f172a"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .quiet_zone(true)
        .build();
    Ok(PairingInfo {
        ws_url,
        token: token.to_string(),
        host_name: host_name.to_string(),
        port,
        selected_ip,
        interfaces,
        qr_svg,
        pairing_json,
        warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_payload_contains_required_keys_and_qr() {
        let info = build_pairing_info(8765, "abc123", "BIURO-PC", None, None).unwrap();
        let value: serde_json::Value = serde_json::from_str(&info.pairing_json).unwrap();
        assert_eq!(value["token"], "abc123");
        assert_eq!(value["host_name"], "BIURO-PC");
        assert!(value["ws_url"].as_str().unwrap().starts_with("ws://"));
        assert!(value["ws_url"].as_str().unwrap().ends_with(":8765/ws"));
        assert!(info.qr_svg.contains("<svg"), "QR SVG: {}", info.qr_svg);
        assert!(info.qr_svg.trim_end().ends_with("</svg>"));
        assert_eq!(info.port, 8765);
        assert!(!info.interfaces.is_empty());
    }

    #[test]
    fn choose_ip_prefers_requested_then_saved_then_recommended() {
        let ifaces = vec![
            NetworkInterface {
                name: "a".into(),
                ip: "192.168.1.10".into(),
                recommended: true,
            },
            NetworkInterface {
                name: "b".into(),
                ip: "10.0.0.5".into(),
                recommended: false,
            },
        ];
        assert_eq!(
            choose_ip(&ifaces, Some("10.0.0.5"), Some("192.168.1.10")),
            "10.0.0.5"
        );
        assert_eq!(
            choose_ip(&ifaces, Some("1.2.3.4"), Some("10.0.0.5")),
            "10.0.0.5"
        );
        assert_eq!(choose_ip(&ifaces, None, None), "192.168.1.10");
    }
}
