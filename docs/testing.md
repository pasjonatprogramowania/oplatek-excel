# Testy i pokrycie kodu

## Warstwy

| Warstwa | Narzędzie | Co sprawdza |
| --- | --- | --- |
| Backend Rust | `cargo test` | migracje SQLite, dynamiczne kolumny, podpisy, XLSX/CSV, serwer WS na żywym porcie, protokół anulowania/timeoutów, PDF (polskie znaki, podpis, tabele, wielostronicowość), formuły, parowanie QR |
| Frontend TS | `tsc --noEmit` + `vite build` | typy komend Tauri, importy, poprawność bundla |
| Tablet Flutter | `flutter analyze` + `flutter test` | serializacja protokołu, ekrany parowania/czuwania/podpisu, responsywne przyciski, eksport podpisu PNG |
| E2E (lokalnie) | `ws_demo` + `scripts/mock_tablet_client.py` | AUTH → SIGNATURE_REQUEST → PNG → SIGNATURE_ACK → zapis w bazie |
| E2E UI (lokalnie) | WebView2 CDP (port 9222) | realne akcje UI/komend Tauri na uruchomionej aplikacji |

## Uruchamianie

```powershell
# Rust
cd desktop/src-tauri; cargo test

# Frontend
cd desktop; npm run build

# Tablet
cd tablet; flutter analyze; flutter test
```

## Pokrycie

- **Flutter:** `flutter test --coverage` zapisuje `tablet/coverage/lcov.info`; w CI artefakt `tablet-coverage`. Do przeglądania: `genhtml tablet/coverage/lcov.info -o tablet/coverage/html` (lcov) lub wtyczka „Coverage Gutters” w VS Code.
- **Rust:** `cargo install cargo-llvm-cov` (wymaga `llvm-tools-preview`), potem:

```powershell
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov
cd desktop/src-tauri; cargo llvm-cov --html
```

Raport: `desktop/src-tauri/target/llvm-cov/html/index.html`. Pokrycie mierzy się tylko dla kodu backendu (frontend jest sprawdzany typami i E2E).
- **Frontend TS:** pokrycie jednostkowe nie jest mierzone — brak komponentów logiki do testów jednostkowych poza warstwą prezentacji; zachowanie pokrywa E2E przez CDP.

## Zasady

1. Bugfix dodaje test regresyjny (albo uzasadnienie, dlaczego repo go nie ma).
2. Testy protokołu są lustrzane w Rust i Darcie wobec `protocol/schema.json`.
3. Żadnych `sleep` w testach poza symulacją heartbeat (krótkie, deterministyczne interwały).
