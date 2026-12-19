# Audyt GUI (impeccable)

- **Zakres:** aplikacja desktopowa (React 19 + Tauri 2, WebView2), tryb jasny i ciemny.
- **Metoda:** detektor Impeccable uruchomiony przez CDP (`impeccable detect --cdp 9222 --target "Katalog" --json`) na działającej aplikacji + przegląd kodu i zrzutów ekranu.

## Ocena (Audit Health Score)

| # | Wymiar | Ocena | Kluczowe ustalenie |
| --- | --- | --- | --- |
| 1 | Dostępność (A11y) | 3 | Jeden niski kontrast (3.4:1) na kodzie zmiennych w trybie ciemnym |
| 2 | Wydajność | 3 | Bundle 945 kB po dodaniu TipTap (desktop: akceptowalne, brak code-split) |
| 3 | Motywy | 4 | Pełny tryb ciemny + jasny, jeden akcent, wyjątki dla papieru/podpisu/QR |
| 4 | Responsywność | 3 | Layout desktopowy stały (min. 1080 px); tablet ma własny, responsywny UI |
| 5 | Integralność implementacji | 3 | Nested cards i dekoracyjne gradienty podziałki zgłoszone przez detektor |
| **Razem** | | **16/20** | **Good** |

## Ustalenia

1. **[P1] Niski kontrast tekstu wtórnego w trybie ciemnym** (`#6b6b76` na `#16161b`, 3.4:1) — kod klucza zmiennej w palecie. Naprawione: `text-slate-400` w ciemnym motywie = `#8f8f9a`.
2. **[P1] Zbyt mały tekst funkcyjny (9–10 px)** — etykieta typu bloku, podpisy kolumn („Data wydania”, „Podpis odbiorcy”), etykieta odstępu. Naprawione: minimum 11 px.
3. **[P2] Niezbalansowane nagłówki** (h1 dokumentu zawija się na jedno słowo) — dodano `text-wrap: balance` dla nagłówków podglądu i edytora.
4. **[P2] Zagnieżdżone karty** (kartka dokumentu w panelu, powierzchnia edytora w karcie inspektora) — usunięto cień kartki i obramowanie powierzchni edytora (edytor jest płaski wewnątrz karty).
5. **[P3] Powtarzające się gradienty** podziałki linijki wyglądają jak dekoracyjne pasy — podziałkę przerobiono na jawne znaczniki (elementy), gradienty usunięte.

## Pozytywne ustalenia

- Spójna paleta 70/20/10: neutralne tła, jeden akcent na akcjach głównych, zieleń wyłącznie dla statusu połączenia.
- Czytelna hierarchia: sidebar → toolbar → tabela/kartka → inspektor; ikony Lucide w jednej grubości.
- Tryb ciemny działa na całym UI, a kartka dokumentu, miniatury podpisów i QR pozostają białe (bo reprezentują papier/obraz).
- Stany: pusty („Brak wierszy”), błąd (toast), oczekiwanie (spinner podpisu), nieaktywne przyciski z uzasadnieniem.

## Rekomendacje

1. `/impeccable polish` po ponownym uruchomieniu detektora na przebudowanej aplikacji (weryfikacja poprawek renderowanych).
2. `/impeccable adapt` dla okna o szerokości < 1080 px (obecnie layout przewiduje min. 1080 px).
3. `/impeccable optimize` jeśli bundle TipTap urośnie dalej (dynamiczny import edytora).

Uwaga: ponowny przebieg detektora na nowym buildzie nie został wykonany w tej sesji; poprawki są w źródle.
