# ADR 0005: Lokalny serwer LAN i parowanie kodem QR

- **Status:** zaakceptowany
- **Data:** 2026-12-19

## Kontekst

Tablet musi połączyć się z desktopem bez chmury, Firebase i konfiguracji sieciowej. Użytkownik ma zeskanować kod i zacząć podpisywać.

## Decyzja

Desktop uruchamia serwer **Axum** (HTTP + WebSocket `/ws`) na `0.0.0.0`, wybierając pierwszy wolny port z zakresu 8765–8775 (sprawdzany także na loopbacku). Parowanie: kryptograficznie losowy token sesji (256 bitów, 64 znaki hex) w SQLite, kod QR z JSON `{"ws_url","token","host_name"}` (generowany w Rust przez `qrcode`, SVG). Tablet autoryzuje się przez `AUTH`, dostaje `AUTH_OK` i utrzymuje heartbeat PING/PONG co 10 s; desktop akceptuje jedno aktywne połączenie.

## Konsekwencje

- Zero konfiguracji serwera; działa w każdej sieci Wi-Fi bez internetu.
- Bezpieczeństwo opiera się na zaufanej sieci LAN i tokenie (brak TLS).
- Konieczna obsługa firewalla (dostęp do sieci prywatnych) i izolacja klientów Wi-Fi.

## Alternatywy

- Bluetooth: wolny transfer obrazów, skomplikowane parowanie na iOS.
- Serwer chmurowy: sprzeczny z wymaganiem offline.
