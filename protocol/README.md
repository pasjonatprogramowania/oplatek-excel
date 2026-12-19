# Protokół Oplatek Catalog v1

Wspólny kontrakt komunikacji WebSocket między aplikacją desktopową (Rust/Tauri — serwer) a tabletem (Flutter — klient). Źródłem prawdy dla kształtu wiadomości jest [`schema.json`](./schema.json).

- Transport: `ws://<LAN_IP>:<PORT>/ws` (zwykły WebSocket, bez TLS, wyłącznie w zaufanej sieci lokalnej).
- Kodowanie: ramki **tekstowe** z JSON UTF-8, każde pole `type` jest dyskryminatorem.
- Limit ramki: **2 MiB** (2 097 152 bajty). Desktop odrzuca więszke ramki i zamyka połączenie.
- Wersja protokołu: `1` (`AUTH_OK.protocol_version`).

## 1. Parowanie kodem QR

Desktop generuje kryptograficznie losowy `session_token` (256 bitów entropii, zapisany w lokalnej bazie SQLite) i udostępnia kod QR zawierający JSON:

```json
{"ws_url":"ws://192.168.1.20:8765/ws","token":"<64 znaki hex>","host_name":"BIURO-PC"}
```

Tablet skanuje QR (albo użytkownik wpisuje `ws_url` i token ręcznie), zapisuje dane połączenia i łączy się z `ws_url`.

## 2. Przepływ połączenia

```text
Tablet                                   Desktop
  |--- otwiera WebSocket /ws ------------->|
  |--- AUTH { token, device_name, platform } --->|   (okno 10 s na autoryzację)
  |<-- AUTH_OK { host_name, protocol_version: 1 }-|   lub AUTH_ERROR + zamknięcie
  |<-- PING --------------------------------|    co 10 s (desktop -> tablet)
  |--- PONG ------------------------------->|
  |--- PING ------------------------------->|    co 10 s (tablet -> desktop)
  |<-- PONG --------------------------------|
  ...
  |<-- SIGNATURE_REQUEST { request_id, record_id, column_id, title, subtitle }
  |--- SIGNATURE_SUBMITTED { request_id, image_png_base64, width, height, signed_at } --->|
  |<-- SIGNATURE_ACK { request_id, status: "ok" } -|
```

### Zasady

1. Po otwarciu gniazda tablet ma **10 s** na przesłanie `AUTH`. Każda inna wiadomość przed autoryzacją kończy się `AUTH_ERROR` i zamknięciem połączenia.
2. Desktop akceptuje **jedno aktywne połączenie tabletu**. Nowe uwierzytelnione połączenie zastępuje poprzednie (stare jest zamykane).
3. Po `AUTH_OK` obie strony wysyłają `PING` co **10 s** i odpowiadają `PONG`. Brak jakiejkolwiek ramki od tabletu przez **35 s** powoduje rozłączenie i anulowanie oczekującego żądania podpisu.
4. Desktop prowadzi **jedno oczekujące żądanie podpisu** naraz. `SIGNATURE_REQUEST` zawiera `request_id` (UUID v4) i pozostaje aktualne do jednego z zdarzeń: `SIGNATURE_SUBMITTED` (z poprawnym PNG), `SIGNATURE_CANCELLED`, `SIGNATURE_CANCEL_BY_HOST`, rozłączenie tabletu.
5. `SIGNATURE_SUBMITTED`:
   - `image_png_base64`: standardowy Base64 **bez** prefiksu `data:image/png;base64,`.
   - Desktop sprawdza nagłówek PNG, dekoduje obraz i porównuje wymiary z `width`/`height` (1–4096 px). Błędne dane → `SIGNATURE_ACK` ze `status: "error"`, żądanie pozostaje aktywne (tablet może ponowić).
   - Po zapisie podpisu w SQLite desktop wysyła `SIGNATURE_ACK { status: "ok" }`.
   - `signed_at` musi być poprawnym czasem RFC 3339 (np. `2026-12-19T14:30:00Z`).
6. `SIGNATURE_CANCELLED` (tablet rezygnuje) i `SIGNATURE_CANCEL_BY_HOST` (desktop anuluje, np. przycisk „Anuluj” w tabeli) nie mają potwierdzenia — obie strony czyszczą stan oczekiwania.
7. Rozłączenie tabletu w trakcie oczekiwania anuluje żądanie po stronie desktopu.

## 3. Wiadomości

| `type` | Kierunek | Pola |
| --- | --- | --- |
| `AUTH` | tablet → desktop | `token`, `device_name`, `platform` (`android`/`ios`/`other`) |
| `AUTH_OK` | desktop → tablet | `host_name`, `protocol_version` = `1` |
| `AUTH_ERROR` | desktop → tablet | `code` (`invalid_token`, `protocol_version`, `malformed_message`, `unauthorized`), `message` |
| `PING` / `PONG` | dwukierunkowo | brak dodatkowych pól |
| `SIGNATURE_REQUEST` | desktop → tablet | `request_id`, `record_id`, `column_id`, `title`, `subtitle` |
| `SIGNATURE_CANCEL_BY_HOST` | desktop → tablet | `request_id` |
| `SIGNATURE_SUBMITTED` | tablet → desktop | `request_id`, `image_png_base64`, `width`, `height`, `signed_at` |
| `SIGNATURE_CANCELLED` | tablet → desktop | `request_id` |
| `SIGNATURE_ACK` | desktop → tablet | `request_id`, `status` (`ok`/`error`), opcjonalne `message` |

## 4. Błędy i kody `AUTH_ERROR`

| Kod | Znaczenie |
| --- | --- |
| `invalid_token` | Token nie zgadza się z tokenem sesji desktopu. |
| `protocol_version` | Nieobsługiwana wersja protokołu (desktop obsługuje wyłącznie wersję 1). |
| `malformed_message` | Niepoprawny JSON, nieznany `type` lub brak wymaganych pól. |
| `unauthorized` | Wiadomość inna niż `AUTH` przed uwierzytelnieniem albo ponowne `AUTH` po autoryzacji. |

Błędy `SIGNATURE_ACK` (`status: "error"`) zawierają czytelny po polsku `message`, np.:

- `"Nieprawidłowy obraz PNG: ..."`
- `"Brak oczekującego żądania podpisu o podanym request_id."`
- `"Nie można zapisać podpisu: ..."`

## 5. Przykłady

```json
{"type":"AUTH","token":"3f1c...","device_name":"Tablet recepcji","platform":"android"}
{"type":"AUTH_OK","host_name":"BIURO-PC","protocol_version":1}
{"type":"SIGNATURE_REQUEST","request_id":"9b0e...","record_id":"c1a2...","column_id":"podpis","title":"Podpis dla: Jan Kowalski","subtitle":"Ile: 2 · Kiedy: 2026-12-19"}
{"type":"SIGNATURE_SUBMITTED","request_id":"9b0e...","image_png_base64":"iVBORw0KGgo...","width":640,"height":220,"signed_at":"2026-12-19T14:30:00Z"}
{"type":"SIGNATURE_ACK","request_id":"9b0e...","status":"ok"}
{"type":"SIGNATURE_ACK","request_id":"9b0e...","status":"error","message":"Nieprawidłowy obraz PNG: brak nagłówka PNG."}
```
