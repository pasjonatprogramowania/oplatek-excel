# Oplatek Catalog / Katalog opłatka

Monorepo systemu katalogowania wydanego opłatka: aplikacja desktopowa (Rust + Tauri v2 + React),
tabletowy pad do podpisu (Flutter, Android/iOS) i wspólny kontrakt protokołu WebSocket.
Wszystko działa offline w lokalnej sieci Wi-Fi — bez chmury i zewnętrznych serwerów.

```text
oplatek-rust/
├── protocol/
│   ├── schema.json        # Kontrakt wiadomości WebSocket v1
│   └── README.md          # Parowanie, stany, błędy, przykłady
├── desktop/               # Tauri v2: React 19 + TS + Vite + Tailwind 4 | Rust: Axum, SQLite, Typst
├── tablet/                # Flutter (Android + iOS): skaner QR, pad podpisu, foreground service
└── scripts/
    └── mock_tablet_client.py   # Symulator tabletu do testów E2E bez urządzenia
```

## Funkcje

**Desktop**

- Tabela jak w Excelu: kolumny dynamiczne (`text`, `number`, `date`, `datetime`, `boolean`, `signature`),
  edycja inline, nawigacja klawiaturą (Tab / Enter / Shift+Enter / Esc), wyszukiwanie, sortowanie.
- Domyślne kolumny: `Imię`, `Nazwisko`, `Ile`, `Kiedy`, `Podpis`.
- Podpisy: „Poproś o podpis” → tablet → podgląd miniatury → „Wyczyść podpis” (lub globalnie).
- Import/eksport `.xlsx` i `.csv` (z polskimi znakami; eksport `.xlsx` może osadzić miniatury PNG podpisów).
- Serwer LAN (Axum, port 8765–8775), parowanie kodem QR, status tabletu i heartbeat w czasie rzeczywistym.
- Kreator szablonu dokumentu (drag & drop): bloki Markdown/zmienna/podpis/odstęp/separator/2 kolumny,
  inspektor właściwości, podgląd na kartce A4/A5 z wybranym wierszem danych.
- Generowanie PDF dla wiersza bez przeglądarki i zewnętrznych programów (Typst w pamięci, font Noto Sans
  z polskimi znakami osadzony w binarce, podpisy PNG osadzane w PDF).

**Tablet (Flutter)**

- Parowanie kodem QR (`mobile_scanner`) albo ręcznie (adres + token), zapamiętanie połączenia, auto-reconnect
  z wykładniczym backoffem.
- Tryb czuwania z opcjonalnym `wakelock_plus`.
- Pad podpisu: rysowanie palcem/rysikiem z wygładzaniem Béziera i naciskiem, eksport przezroczystego PNG
  przyciętego do granic rysunku (maks. 1024 px szerokości), „Wyczyść / Anuluj / Wyślij” + potwierdzenie ACK.
- Powiadomienia lokalne o prośbie o podpis, gdy aplikacja jest w tle; na Androidzie Foreground Service
  utrzymuje połączenie LAN (iOS ma ograniczenia systemowe w tle).

## Wymagania

- Windows 10/11 z **WebView2** (Tauri), **Visual Studio Build Tools** (MSVC) + Rust stable ≥ 1.92.
- **Node.js** ≥ 20 i npm.
- **Flutter** 3.50+ (dla tabletu; Android SDK/JDK 17+ i ewentualnie Xcode na macOS).
- Wszystkie urządzenia w tej samej sieci Wi-Fi.

## Szybki start — zasady włączania projektu

1. **Jedna komenda lokalnie (zalecane na Windows)** — buduje i uruchamia obie aplikacje (APK na emulatorze `Pixel_API36` + okno desktopowe):
   ```powershell
   .\scripts\run-apps.ps1                  # zbuduj i uruchom desktop + tablet
   .\scripts\run-apps.ps1 -SkipBuild       # uruchom bez ponownego budowania
   .\scripts\run-apps.ps1 -Target desktop  # tylko aplikacja desktopowa
   .\scripts\run-apps.ps1 -Target tablet   # tylko APK na emulatorze
   .\scripts\run-apps.ps1 -Avd Pixel_API36 # własna nazwa emulatora AVD
   ```
2. **Przez Docker** (Android APK, Windows EXE/NSIS, Linux `.deb`/`.rpm` — wymaga więcej RAM w WSL2):
   ```powershell
   docker buildx bake
   .\scripts\run-docker-apps.ps1
   ```
   Szczegóły i pojedyncze targety w sekcji **„Budowa i uruchomienie przez Docker”** poniżej. iOS (`.ipa`) i macOS (`.dmg`) wymagają macOS/Xcode (CI).
3. **Tryb developerski:**
   - Desktop: `cd desktop && npm run tauri dev`
   - Tablet: `cd tablet && flutter run`
4. **Sieć i pierwsze uruchomienie:**
   - W Zaporze Windows zezwól aplikacji na **sieci prywatne** (port serwera `8765–8775`).
   - Fizyczny tablet i komputer muszą być w tej samej sieci Wi-Fi (bez izolacji klientów).
   - Z emulatora Androida łączysz się z komputerem adresem `10.0.2.2` (port `8765`) albo lokalnym IP hosta.

## Desktop: uruchomienie i budowa

```powershell
cd desktop
npm install
npm run tauri dev          # tryb developerski (Vite + Tauri)
npm run tauri build        # binarka release + instalatory (NSIS/MSI)
npm run tauri build -- --no-bundle   # tylko binarka release (bez instalatora)
```

Sama binarka Tauri po uruchomieniu nie wymaga Node, Pythona ani żadnych zewnętrznych programów
(fonty i logika PDF są wkompilowane). Baza danych: `%APPDATA%\pl.oplatek.katalog\oplatek.db`.

Testy backendu:

```powershell
cd desktop/src-tauri
cargo test
```

Testy i typy frontendu:

```powershell
cd desktop
npm run build              # tsc --noEmit + vite build
```

## Tablet: uruchomienie i budowa

```powershell
cd tablet
flutter pub get
flutter run                # na podłączonym tablecie/emulatorze
flutter build apk --release     # Android (APK)
flutter build appbundle        # Android (AAB, do Play)
flutter build ios             # iOS (tylko na macOS z Xcode; IPA przez flutter build ipa)
```

Weryfikacja:

```powershell
cd tablet
flutter analyze
flutter test
```

## Budowa i uruchomienie przez Docker

Konteneryzowana budowa artefaktów (wymaga Dockera z BuildKit/buildx):

```powershell
docker buildx bake                    # wszystko: tablet-android, desktop-linux, desktop-windows
docker buildx bake tablet-android      # APK tabletu (Android)
docker buildx bake tablet-test         # tylko flutter analyze + flutter test
docker buildx bake desktop-windows     # EXE + instalator NSIS
docker buildx bake desktop-linux       # .deb i .rpm
```

Wyniki trafiają do `dist-docker/` (np. `dist-docker/tablet-android/oplatek-tablet.apk`,
`dist-docker/desktop-windows/oplatek-desktop.exe`, `dist-docker/desktop-linux/*.deb`).

Uruchomienie zbudowanych aplikacji:

```powershell
.\scripts\run-docker-apps.ps1                  # tablet + desktop
.\scripts\run-docker-apps.ps1 -Build           # najpierw docker buildx bake
.\scripts\run-docker-apps.ps1 -Target tablet   # tylko tablet
.\scripts\run-docker-apps.ps1 -Target desktop  # tylko desktop
.\scripts\run-docker-apps.ps1 -Target tablet -Avd Pixel_API36
```

Dla tabletu skrypt w razie potrzeby uruchomi emulator AVD, poczeka na boot, zainstaluje APK i od razu otworzy aplikację. Ręcznie:

```powershell
adb install -r dist-docker/tablet-android/oplatek-tablet.apk
adb shell am start -n pl.oplatek.oplatek_tablet/.MainActivity
Start-Process dist-docker/desktop-windows/oplatek-desktop.exe
```

iOS (`.ipa`) i macOS (`.dmg`) nadal wymagają macOS z Xcode — buduje je CI (GitHub Actions).

## Powtarzalne uruchomienie lokalne (bez Dockera)

Skrypt `scripts/run-apps.ps1` buduje i od razu uruchamia obie aplikacje natywnie (APK na emulatorze `Pixel_API36` oraz okno Windows):

```powershell
.\scripts\run-apps.ps1                  # zbuduj i uruchom obie aplikacje
.\scripts\run-apps.ps1 -SkipBuild       # uruchom bez ponownego budowania
.\scripts\run-apps.ps1 -Target tablet   # tylko APK na emulatorze
.\scripts\run-apps.ps1 -Target desktop  # tylko aplikacja desktopowa
.\scripts\run-apps.ps1 -Avd Pixel_API36
```

## Wydania (GitHub Actions)

Workflow [`.github/workflows/release.yml`](.github/workflows/release.yml) uruchamia się automatycznie po zmianach na `master`/`main` (wersja z `desktop/src-tauri/Cargo.toml` → tag `v<wersja>`) albo po tagu `v*`; po zbudowaniu artefaktów wydanie jest publikowane automatycznie z notatkami z historii git:

| Platforma | Artefakt | Runner |
| --- | --- | --- |
| Windows | `.msi` / `.exe` (NSIS) | `windows-latest` |
| Linux | `.deb`, `.AppImage`, `.rpm` | `ubuntu-22.04` |
| macOS | `.dmg` (binarka universal: Apple Silicon + Intel) | `macos-latest` |
| Android | `.apk` | `ubuntu-latest` |
| iOS | niepodpisany `.ipa` | `macos-latest` |

```powershell
git tag v1.0.0
git push origin v1.0.0
```

Uwagi:

- **iOS/macOS bez własnego Maca:** buildy iOS i macOS wykonuje runner macOS udostępniany przez GitHub Actions (tak jak w typowych poradnikach CI dla iOS). `xtool` (SwiftPM na Linux/Windows) nie obsługuje projektów Xcode/Flutter, dlatego nie jest tu używany.
- **Podpisywanie:** artefakty są domyślnie niepodpisane. Do instalacji na iPhonie/iPadzie potrzebny jest certyfikat Apple (sekret `APPLE_CERTIFICATE` i profil), do sklepu Android keystore, do Windows certyfikat Authenticode, a do macOS notaryzacja. Bez nich instalatory działają tylko z obejściami systemowymi.
- Lokalnie zweryfikowano build Windows; joby Linux/macOS/iOS są przeznaczone wyłącznie dla CI (wymagają środowisk tych systemów).

## Parowanie tablet–desktop

1. Uruchom aplikację desktopową i otwórz widok **„Połączenie z tabletem”**.
2. Wybierz interfejs sieciowy (jeśli komputer ma kilka adresów IP).
3. Na tablecie uruchom aplikację i zeskanuj kod QR (albo wpisz adres `ws://<IP>:<PORT>/ws` i token).
4. Status w desktopie zmieni się na `Połączono: <nazwa tabletu>`.

**Zapora sieciowa (Windows):** przy pierwszym uruchomieniu zezwól aplikacji na połączenia w sieciach
prywatnych (a nie publicznych), inaczej tablet nie połączy się z serwerem. Port serwera (8765–8775)
jest widoczny w widoku połączenia. Na Androidzie/iOS oba urządzenia muszą być w tej samej podsieci
(bez izolacji klientów w sieci Wi-Fi).

## E2E bez fizycznego tabletu

Serwer demo (bez GUI) z automatyczną prośbą o podpis:

```powershell
cd desktop/src-tauri
cargo run --features ws-demo --bin ws_demo -- --auto-request
```

W drugim terminalu symulator tabletu (tylko biblioteka standardowa Pythona):

```powershell
python scripts/mock_tablet_client.py --url ws://<IP>:<PORT>/ws --token <TOKEN>
# albo z całym JSON-em z kodu QR:
python scripts/mock_tablet_client.py --pairing '{"ws_url":"ws://192.168.1.10:8765/ws","token":"...","host_name":"PC"}'
```

Skrypt łączy się przez WebSocket, autoryzuje tokenem, odbiera `SIGNATURE_REQUEST`, wysyła wygenerowany
testowy podpis PNG i kończy z kodem 0, gdy desktop potwierdzi zapis (`SIGNATURE_ACK status=ok`).
`ws_demo` wypisuje też dane parowania, dzięki czemu tablet można przetestować ręcznie bez GUI.

## Protokół WebSocket

Kontrakt: [`protocol/schema.json`](protocol/schema.json), opis przepływu: [`protocol/README.md`](protocol/README.md).
Typy wiadomości: `AUTH`, `AUTH_OK`, `AUTH_ERROR`, `PING`, `PONG`, `SIGNATURE_REQUEST`,
`SIGNATURE_CANCEL_BY_HOST`, `SIGNATURE_SUBMITTED`, `SIGNATURE_CANCELLED`, `SIGNATURE_ACK`.
Limit ramki 2 MiB, walidacja nagłówka PNG i wymiarów podpisu po stronie Rusta.

## Bezpieczeństwo i prywatność

- Brak chmury, Firebase i zewnętrznych serwerów; dane nie opuszczają lokalnej sieci.
- Token parowania (256 bitów entropii) jest zapisany w lokalnej bazie SQLite.
- Połączenie WS jest nieszyfrowane (`ws://`) i przeznaczone wyłącznie dla zaufanej sieci lokalnej.
- Podpisy i dane wierszy pozostają w bazie do ręcznego wyczyszczenia przez użytkownika.

## Licencje

- Kod aplikacji: MIT.
- Font **Noto Sans** (`desktop/src-tauri/assets/fonts/`) — SIL Open Font License 1.1.
