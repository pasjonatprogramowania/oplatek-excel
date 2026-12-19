# Architektoniczne rekordy decyzji (ADR)

Katalog decyzji architektonicznych projektu **Katalog opłatka**. Każdy rekord opisuje kontekst, decyzję, konsekwencje i odrzucone alternatywy. Format: lekki ADR Michaela Nygarda (numery rosnące, status, data).

| Nr | Decyzja |
| --- | --- |
| [0001](0001-monorepo-i-kontrakt-websocket.md) | Monorepo i wspólny kontrakt WebSocket |
| [0002](0002-tauri-2-react-desktop.md) | Tauri 2 + React 19 jako aplikacja desktopowa |
| [0003](0003-sqlite-lokalny-magazyn.md) | SQLite jako lokalny magazyn danych |
| [0004](0004-typst-pdf-w-binarce.md) | Typst do generowania PDF w binarce |
| [0005](0005-lan-serwer-i-parowanie-qr.md) | Lokalny serwer LAN i parowanie kodem QR |
| [0006](0006-flutter-tablet-i-foreground-service.md) | Flutter na tablet + usługa pierwszoplanowa Androida |
| [0007](0007-formuly-kolumn-w-backendzie.md) | Formuły kolumn obliczane w backendzie |
| [0008](0008-testy-i-ci-cd.md) | Strategia testów i CI/CD na GitHub Actions |

Zasady: nowa decyzja = nowy plik `NNNN-krotki-tytul.md`; zmiana dotychczasowej decyzji = nowy ADR oznaczający poprzedni jako „zastąpiony”, nigdy edycja historii.
