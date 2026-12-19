# DESIGN.md - system projektowy Katalog opłatka

## Tryby

- **Desktop (Operate):** precyzja i skanowalność - tabela jak arkusz, trzy widoki (Tabela, Kreator dokumentu, Połączenie z tabletem), inspektor właściwości.
- **Tablet (Operate):** jeden ekran = jedna akcja (parowanie → czuwanie → podpis), duże przyciski dotykowe.
- **Dokument (Read):** kartka A4/A5 z typografią zbliżoną do wydruku.

## Paleta (zasada 70/20/10)

| Rola | Jasny motyw | Ciemny motyw |
| --- | --- | --- |
| 70% - tło/powierzchnie | `#e9ebee` tło, `#f5f6f8` powierzchnie, `#eceef1` wtórne | `#0b0b0d` tło, `#16161b` powierzchnie, `#1b1b20` wtórne |
| 20% - tekst/obramowania | `#0f172a`, `#475569`, `#9a9aa6`; obramowania `#d6d9de` | `#f2f2f5`, `#9a9aa6`, `#6b6b76`; obramowania `#2a2a33` |
| 10% - akcent | akcja główna (przycisk primary), aktywna nawigacja | ten sam akcent |
| Semantyczne | sukces `#34d399` (tylko status), błąd `#f87171` | jak obok |

Akcent nigdy nie służy do dekoracji - tylko akcja główna, aktywny element nawigacji i pieczęć marki. Tablet używa ciemnej palety (użycie w słabym świetle przy stole), desktop jasnej (biuro w dzień) z trybem ciemnym.

## Typografia

- Rodzina: „Segoe UI”, system-ui; dokumenty PDF: **Noto Sans** (wbudowany, polskie znaki).
- Skala UI: 11/12/13/14/16/18/24/30 px; nagłówki 600-700, treść 400.
- Dokument: 11 pt bazowo, nagłówki H1 ×1.45, H2 ×1.28, H3 ×1.12; interlinia regulowana (0.6-2.5×).

## Przestrzeń i kompozycja

- Siatka: sidebar 240 px, treść elastyczna, inspektor 300-360 px; odstępy 4/8/12/16/24 px.
- Kartka dokumentu: proporcje 210:297 (A4) i 148:210 (A5), podziałka w mm nad kartką, marginesy strony 20/18 mm.
- Tablety: pojedyncza kolumna do 560 px szerokości, przyciski ≥56 px wysokości.

## Komponenty

- `btn-primary` (akcent, jedna na widok), `btn-secondary`, `btn-ghost`, `btn-danger`; `field`, `label`.
- Tabela danych: sticky nagłówek, wiersze inline-edit, komórka formuły read-only, komórka podpisu z miniaturą/żądaniem.
- Karty: jedna warstwa; bez zagnieżdżania kart (edytor wewnątrz karty jest płaski).
- Ikony: Lucide, jedna grubość; bez emoji jako ikon systemu.
- Stany: hover, focus-visible, disabled, loading, empty, error (toast + inline).

## Motywy

Jasny/ciemny przełączany w stopce sidebara, zapamiętywany w `localStorage` (`oplatek-theme`), klasa `dark` na `<html>`. Elementy reprezentujące papier i obrazy (`paper-sheet`, `signature-preview`, `qr-surface`) zawsze pozostają białe.

## Zakazane

Gradienty jako dekoracja, glassmorphism, kolorowe karty dekoracyjne, cień bez przesunięcia, więcej niż jeden akcent, tekst funkcyjny poniżej 11 px, emoji zamiast ikon, zagnieżdżone karty.
