# ADR 0007: Formuły kolumn obliczane w backendzie

- **Status:** zaakceptowany
- **Data:** 2026-12-19

## Kontekst

Tabela ma podstawowo działać jak arkusz: sumowanie, mnożenie, wartości zależne od wiersza i agregaty po wszystkich wierszach (SUM, AVG...). Te same wartości muszą widzieć UI, eksport i PDF.

## Decyzja

Nowy typ kolumny `formula` z polem `formula` (migracja v2). Ewaluator w Ruście (`formula.rs`): `{{klucz}}` (wartość wiersza), liczby, tekst w cudzysłowach, `+ - * / ( )`, `SUM/AVG/MIN/MAX/COUNT({{k}})`, `ROUND(wyrażenie, cyfry)`. Wartości są dopisywane do wiersza przy `list_records`/`get_record` (nie są zapisywane w `values_json`), więc zawsze są aktualne; błędna formuła daje `#BŁĄD!: ...` zamiast wywracać aplikację. Edycja komórek formuł jest zablokowana.

## Konsekwencje

- Jedno źródło prawdy dla UI, CSV/XLSX i PDF; brak migracji danych przy każdej zmianie źródła.
- Formuły nie mogą odwoływać się do innych formuł (liczone z surowych wartości) i nie są rekurencyjne.
- Koszt: liniowo `liczba formuł × liczba wierszy` przy odczycie.

## Alternatywy

- Obliczanie we frontendzie: rozjazd z PDF/eksportem.
- Zapis wartości do bazy i przeliczanie triggerami: skomplikowane i podatne na niespójność.
