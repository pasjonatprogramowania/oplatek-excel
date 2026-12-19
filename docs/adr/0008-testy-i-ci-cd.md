# ADR 0008: Strategia testów i CI/CD na GitHub Actions

- **Status:** zaakceptowany
- **Data:** 2026-12-19

## Kontekst

Monorepo ma trzy toolchainy (Rust, Node, Flutter). Regresje dotyczą głównie protokołu, SQLite, importu/eksportu i generowania PDF.

## Decyzja

- **Rust:** testy jednostkowe i integracyjne w modułach (`cargo test`), w tym WS na żywym porcie, round-trip XLSX/CSV, PDF z polskimi znakami i podpisem, formuły, migracje.
- **Frontend:** `tsc --noEmit` + `vite build`.
- **Flutter:** `flutter analyze` + `flutter test` (serializacja protokołu, widżety, eksport podpisu), `--coverage` w CI.
- **E2E na żywo:** `ws_demo` + `scripts/mock_tablet_client.py`, a w UI desktopowym sterowanie przez CDP (WebView2 remote debugging) w środowisku deweloperskim.
- **CI (`.github/workflows/ci.yml`):** trzy joby (Rust Windows, frontend Ubuntu, tablet Ubuntu) na push/PR.
- **CD (`.github/workflows/release.yml`):** po tagu `v*` buduje w macierzy Windows/Linux/macOS instalki desktopu (tauri-action, macOS universal) oraz APK Androida i niepodpisany IPA iOS (runner macOS), dołączając wszystko do draftu wydania.

## Konsekwencje

- Każdy PR sprawdza wszystkie trzy warstwy; brak testów iOS w CI (wymaga macOS - poza zakresem).
- Windows runner jest wolniejszy i droższy, ale Tauri/WebView2 najlepiej testować na docelowym systemie.
- Release wymaga uzupełnienia sekretów podpisywania (certyfikat/keystore), inaczej artefakty są niepodpisane.

## Alternatywy

- Testy tylko na Linux: problemy MSVC/WebView2 wykrywane dopiero lokalnie.
- Brak CD: ręczne budowanie i wrzucanie artefaktów.
