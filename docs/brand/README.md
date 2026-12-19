# Identyfikacja wizualna (brand)

Materiały marki obu aplikacji. Obie ikony i loga korzystają z jednej, wspólnej geometrii wektorowej (SVG), wyprowadzonej z koncepcji minimalistycznych przygotowanych dla `Katalog opłatka` i `Oplatek Pad` oraz wyeksportowanych w pełnej ostrości do rastrów desktopowych i mobilnych.

## Pliki

| Plik | Zastosowanie |
| --- | --- |
| `oplatek-desktop-icon.svg` | Ikona aplikacji desktopowej (`512×512`, `rx=112`) |
| `oplatek-desktop-logo.svg` | Logo poziome z wordmarkiem „Katalog opłatka” (`EWIDENCJA WYDAŃ`) |
| `oplatek-tablet-icon.svg` | Ikona aplikacji tabletowej (`512×512`, `rx=112`) |
| `oplatek-tablet-logo.svg` | Logo poziome „Oplatek Pad” (`PAD DO PODPISU`) |

## Strategia marki

- **Kategoria:** lokalne narzędzie biurowo-parafialne do ewidencji wydanego opłatka z podpisem odbiorcy i wydrukiem potwierdzeń PDF.
- **Odbiorca:** parafia, kancelaria, osoba wydająca opłatek przy stole oraz odbiorca podpisujący się na tablecie.
- **Obietnica:** „Każdy opłatek ma swoje potwierdzenie”.
- **Wspólna metafora (spójność Desktop ↔ Mobile):** pionowy, prostokątny opłatek w kolorze ciepłego kremu pszennego (`#F4E6CC`) z dyskretnie zagiętym/nadłamanym prawym górnym rogiem (`#DFC89E`), osadzony na jednolitym ciemnym tuszu (`#101014`). Ten sam kształt reprezentuje jednocześnie tradycyjny opłatek i kartkę dokumentu potwierdzenia.
  - **Desktop (`Katalog opłatka`):** trzy spokojne linie wierszy ewidencji (`#101014`) oraz zintegrowana wewnątrz prawego dolnego pola bursztynowa pieczęć potwierdzenia (`#FFB86B`) z czystym znakiem akceptacji.
  - **Mobile / Tablet (`Oplatek Pad`):** dokładnie ten sam opłatek i marginesy, z pojedynczym płynnym podpisem kaligraficznym w kolorze bursztynu (`#FFB86B`) opartym o spokojną linię podpisu (`#101014`).
- **Czego unikać:** choinek, gwiazdek, ozdobnych herbów, „świątecznego” kiczu, gradientów dekoracyjnych, cieni i tekstu w ikonach.

## Paleta

| Rola | Hex | Użycie |
| --- | --- | --- |
| Tusz (tło) | `#101014` | tło obu ikon, linie ewidencji, linia podpisu, tekst wordmarku |
| Krem opłatka | `#F4E6CC` | wspólna bryła opłatka / karty dokumentu |
| Zagięcie opłatka | `#DFC89E` | prawy górny narożnik karty |
| Bursztyn (akcent) | `#FFB86B` | pieczęć potwierdzenia (desktop), podpis (tablet), akcja główna (`kAccent`) |
| Tekst wtórny | `#9A9AA6` | deskryptor wordmarku |
| Sukces | `#34D399` | status połączenia w UI |

## Zasady eksportu i użycia

1. **Desktop (`desktop/src-tauri/icons/`):** kontener squircle (`rx=112` na siatce `512×512`) z przezroczystym tłem poza narożnikami (`RGBA`): `32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.png` (`512×512`) oraz wielorozmiarowe `icon.ico` (`16, 24, 32, 48, 64, 128, 256 px`).
2. **Mobile / Tablet (`tablet/`):** pełne, jednolite tło `#101014` od krawędzi do krawędzi (*full-bleed*, bez zaokrąglonych przezroczystych narożników), z opłatkiem w bezpiecznej strefie środka (~50% szerokości × ~65% wysokości):
   - `tablet/assets/icon/app_icon.png` (`1024×1024` `RGBA`, pełne krycie),
   - Android `tablet/android/app/src/main/res/mipmap-*/ic_launcher.png` (`48–192 px`, `RGBA`, pełne krycie),
   - iOS `tablet/ios/Runner/Assets.xcassets/AppIcon.appiconset/Icon-App-*.png` (wszystkie rozmiary z `Contents.json`, `RGB` bez kanału alfa).
3. Nie zmieniaj kolorów opłatka ani akcentu na spoza palety; nie dodawaj cieni, gradientów ani ramek zewnętrznych.
4. Ikona może występować samodzielnie; wordmark wyłącznie w układzie poziomym z ikoną po lewej.
