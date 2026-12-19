# Identyfikacja wizualna (brand)

Materiały marki obu aplikacji. Logo są wektorowe (SVG) i pochodzą z systemu geometrycznego, nie z bitmapowego generatora: obraz AI nie skalowałby się czysto do ikony 16 px ani do wydruku.

## Pliki

| Plik | Zastosowanie |
| --- | --- |
| `oplatek-desktop-icon.svg` | Ikona aplikacji desktopowej (512×512) |
| `oplatek-desktop-logo.svg` | Logo poziome z wordmarkiem „Katalog opłatka” |
| `oplatek-tablet-icon.svg` | Ikona aplikacji tabletowej (512×512) |
| `oplatek-tablet-logo.svg` | Logo poziome „Oplatek Pad” |

## Strategia marki

- **Kategoria:** narzędzie biurowe do ewidencji wydań opłatka z podpisem odbiorcy.
- **Odbiorca:** parafia, biuro/kancelaria, osoba wydająca opłatek przy stole.
- **Obietnica:** „Każdy opłatek ma swoje potwierdzenie” — papierowa powaga ewidencji, ale bez cyfrowego chłodu.
- **Metafora rdzenia:** okrągły opłatek jako kartka dokumentu. W ikonie desktopowej jego wnętrze wypełnia imitacja tekstu (linie akapitu) z małym podpisem, a pieczęć „za potwierdzenie” przejmuje krzyż. W ikonie tabletowej okrąg opłatka zamyka odręczną linię podpisu z pętlą, zakończoną stalówką.
- **Czego unikać:** choinek, gwiazdek, ozdobnych herbów, „świątecznego” kiczu, losowych zwierząt i błyskotek.

## Paleta

| Rola | Hex | Użycie |
| --- | --- | --- |
| Tusz | `#101014` / `#0B0B0D` | tło ikon, tekst wordmarku |
| Krem opłatka | `#F4E2BE` | opłatek w znaku desktopu |
| Amber (akcent) | `#FFB86B` | pieczęć, linia podpisu, akcja główna |
| Tekst jasny | `#F2F2F5` | znak tabletowy na ciemnym tle |
| Tekst wtórny | `#9A9AA6` | deskryptor wordmarku |
| Sukces | `#34D399` | status połączenia |

## Zasady

1. Znak zawsze na jednolitym tle (tusz dla desktopu, near-black dla tabletu); minimalny margines ochronny równy promieniowi opłatka.
2. Ikona może stać samodzielnie; wordmark tylko w wersji poziomej z ikoną po lewej.
3. Nie zmieniaj kolorów opłatka ani pieczęć na inne niż w palecie; nie dodawaj cieni, gradientów i obrysów.
4. Minimalna wielkość: ikona 16 px (uproszczona), wordmark 140 px szerokości.

## Uwaga o generatorze obrazów

Próba wygenerowania tablic brand-kit przez natywny model obrazów nie powiodła się (pusty balans API dostawcy), dlatego znaki dostarczono jako autorskie SVG. Jeśli chcesz wersję obrazową (tablicę brand-kit do prezentacji), mogę ponowić generowanie po uzupełnieniu balansu albo przez fallback `impeccable generate-image` (klucz OpenAI użytkownika).
