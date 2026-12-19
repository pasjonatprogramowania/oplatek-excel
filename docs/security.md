# Bezpieczeństwo

## Model zagrożeń

Aplikacja działa w zaufanej sieci lokalnej (dom, parafia, biuro). Chronimy: dane osobowe obdarowanych i obrazy podpisów w bazie lokalnej, dostęp do serwera podpisu w sieci LAN oraz integralność plików importowanych i podpisów przesyłanych z tabletu.

## Wdrożone zabezpieczenia

**Połączenie tablet–desktop**

- Token parowania 256-bitowy (64 znaki hex), porównywany w czasie niezależnym od treści (`tokens_match`).
- Limit ramki WS 2 MiB po obu stronach; limit obrazu PNG 1,5 MB po dekodowaniu.
- Walidacja PNG: nagłówek sygnatury, dekodowanie, wymiary 1–4096 px i zgodność z zadeklarowanymi, limit rozmiaru bufora.
- Timeout autoryzacji (10 s), idle timeout (35 s bez ramki), heartbeat PING/PONG; jedno aktywne połączenie tabletu.
- Odrzucanie połączeń z nagłówkiem `Origin` (tablet to natywny klient; blokuje użycie skradzionego tokenu przez stronę WWW w LAN).
- Odrzucanie adresów zdalnych spoza loopback / zakresów prywatnych / link-local.
- 750 ms opóźnienia po błędnym tokenie (utrudnia zgadywanie) + zamknięcie połączenia.
- Brak chmury, telemetrii i zewnętrznych serwerów.

**Aplikacja desktopowa**

- CSP w WebView2 ogranicza źródła skryptów i połączeń.
- Parametryzowane zapytania SQL (rusqlite), brak konkatenacji SQL.
- Wartości komórek walidowane (tylko skalarne typy JSON), nazwy kolumn i formuły mają limity długości.
- Wstawianie danych do Typst przez escaping/`typst_string`, kolor tylko jako walidowany `#rrggbb`.
- PDF generowany lokalnie w pamięci; pliki eksportu zapisywane wyłącznie przez natywny dialog użytkownika.
- Podpis PNG wyświetlany jako `data:` URL ograniczony do obrazu.
- Jeden dostęp do bazy za `Mutex` (spójność zapisów), `PRAGMA foreign_keys = ON`.

**Tablet**

- Dane połączenia w sandboxowanym magazynie aplikacji (SharedPreferences).
- Eksport podpisu przycinany i skalowany (maks. 1024 px), przesyłany jako PNG w Base64.

## Znane ryzyka rezydualne

1. `ws://` jest nieszyfrowane: ktoś z dostępem do sieci LAN (ARP spoofing/rogue AP) może podsłuchać token i podpis. Mitygacja: zaufana sieć, izolacja klientów Wi-Fi; w niezaufanej sieci użyj VPN lub wss przez reverse proxy.
2. Token jest przechowywany jawnie w SQLite / SharedPreferences (ochrona = uprawnienia użytkownika systemu).
3. Podpis „odbiorcy” nie jest kryptograficznym poświadczeniem tożsamości - to odręczny podpis wizualny.
4. Aplikacja nie ma loginu do UI: dostęp = konto Windows użytkownika i jego plik bazy.
5. Brak podpisania instalatorów/APK w CI (wymaga certyfikatów użytkownika).

## Procedury

- **Unieważnienie parowania:** usuń token w bazie (`settings.session_token`) i uruchom aplikację ponownie - tablet wymaga nowego QR. Tablet „Rozłącz i zapomnij parowanie” czyści zapisane dane.
- **Backup:** kopia `%APPDATA%\pl.oplatek.katalog\oplatek.db`.
- **Zgłaszanie podatności:** do właściciela repozytorium (prywatne zgłoszenie, bez publicznego issue).
