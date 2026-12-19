# ADR 0002: Tauri 2 + React 19 jako aplikacja desktopowa

- **Status:** zaakceptowany
- **Data:** 2026-12-19

## Kontekst

Desktop ma być samodzielną binarką offline z ładnym biurowym UI, tabelą jak w Excelu, serwerem LAN, bazą SQLite i generatorem PDF. Wymagany jest Windows (docelowo też macOS/Linux).

## Decyzja

**Tauri 2** (Rust backend + systemowy WebView2) i **React 19 + TypeScript + Vite + Tailwind CSS 4** we frontendzie. Komendy Tauri (`invoke`) są jedynym mostkiem frontend–backend; zdarzenia huba trafiają do UI przez `listen` (`tablet-status`, `signature-saved`).

## Konsekwencje

- Mała binarka (~55 MB z Typst) i brak Node/Pythona w czasie działania.
- Cały kod wrażliwy (baza, WS, PDF, pliki) w Ruście; frontend tylko prezentuje.
- Zależność od WebView2 (jest w Windows 10/11; MSIX może go dołączyć).
- Build release wymaga `custom-protocol` (Tauri CLI); ręczne `cargo build --release` daje tryb dev wskazujący na `localhost:1420`.

## Alternatywy

- Electron: cięższy (~150 MB+), Node w runtime.
- Czysty Rust GUI (egui/iced): brak dojrzałych komponentów tabeli i edytora treści.
