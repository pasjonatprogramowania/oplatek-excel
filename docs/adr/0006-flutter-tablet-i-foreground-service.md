# ADR 0006: Flutter na tablet + usługa pierwszoplanowa Androida

- **Status:** zaakceptowany
- **Data:** 2026-12-19

## Kontekst

Tablet ma działać jako bezprzewodowy pad podpisu (Android i iOS), skanować QR, rysować podpis palcem/rysikiem, wysyłać przezroczysty PNG i nie zasypiać w trakcie wydawania.

## Decyzja

**Flutter** (jeden kod na oba systemy) z pakietami: `web_socket_channel`, `mobile_scanner`, `shared_preferences`, `wakelock_plus`, `flutter_local_notifications`, `uuid`. Podpis rysowany własnym `CustomPainter` (krzywe Béziera, ciśnienie rysika), eksport przez `PictureRecorder` → przycięty przezroczysty PNG (maks. 1024 px). Na Androidzie natywna usługa pierwszoplanowa (`LanConnectionService`, Kotlin, `dataSync`) utrzymuje połączenie WS w tle; na iOS UI jasno informuje o ograniczeniach tła.

## Konsekwencje

- Jedna implementacja UI dla Androida i iOS; iOS wymaga macOS do zbudowania.
- Powiadomienia lokalne wymagają uprawnień (Android 13+ `POST_NOTIFICATIONS`).
- `ws://` jest nieszyfrowane; token trafia do sandboxowanego magazynu aplikacji (SharedPreferences).

## Alternatywy

- Dwie natywne aplikacje: podwójna praca przy prostym padzie.
- PWA w przeglądarce: brak niezawodnego tła i rysowania rysikiem.
