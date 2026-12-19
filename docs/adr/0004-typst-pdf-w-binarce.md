# ADR 0004: Typst do generowania PDF w binarce

- **Status:** zaakceptowany
- **Data:** 2026-12-19

## Kontekst

PDF musi powstawać na komputerze użytkownika bez Chrome, `wkhtmltopdf` i innych zewnętrznych programów, z polskimi znakami, tabelami, kolumnami i osadzonymi podpisami PNG.

## Decyzja

**Typst 0.15** przez `typst-as-lib` (szablony w pamięci) + `typst-pdf`. Bloki JSON szablonu są konwertowane na źródło Typst: Markdown → znaczniki Typst (nagłówki, listy, tabele, pogrubienie, kursywa, podkreślenie, przekreślenie, kolor, kod, linki), zmienne `{{klucz}}` → wartości wiersza, podpisy PNG → `sys.inputs` (bez plików pośrednich). Font **Noto Sans** (Regular/Bold/Italic/BoldItalic) jest wkompilowany przez `include_bytes!`. Ustawienia: `lang: "pl"`, tekst zawsze przez `typst_str`/escaping.

## Konsekwencje

- Wektorowy, powtarzalny PDF offline; jedna binarka.
- Czas kompilacji release wzrasta (Typst ~10 min na 16 rdzeniach), binarka ~55 MB.
- API `typst-as-lib` nie jest stabilne (przyszłe aktualizacje wymagają testów).

## Alternatywy

- `genpdf`: brak tabel/kolumn i słaby Markdown.
- `printpdf`/`krilla`: pełna kontrola, ale trzeba by napisać własny układ tekstu.
- Chromium headless: zakazane przez wymagania (zewnętrzna przeglądarka).
