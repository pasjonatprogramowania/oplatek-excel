# ADR 0003: SQLite jako lokalny magazyn danych

- **Status:** zaakceptowany
- **Data:** 2026-12-19

## Kontekst

Dane (kolumny dynamiczne, wiersze, podpisy, szablony) muszą być trwałe, lokalne, transakcyjne i łatwe do backupu. Podpisy to obrazy PNG powiązane z wierszem i kolumną.

## Decyzja

**SQLite** przez `rusqlite` (bundled, bez zależności od systemowej biblioteki) z migracjami opartymi o `PRAGMA user_version`:

- `columns(id, key, label, col_type, position, required, formula)` — stabilny `key` niezależny od nazwy,
- `records(id, values_json, created_at, updated_at)`,
- `signatures(id, record_id, column_id, png_blob, signed_at, UNIQUE(record_id, column_id))` z `ON DELETE CASCADE`,
- `templates`, `settings` (token sesji, wybrany interfejs).

`PRAGMA foreign_keys = ON`, jedno połączenie za `Mutex` (zapisy serializowane).

## Konsekwencje

- Jeden plik bazy w `%APPDATA%\pl.oplatek.katalog\oplatek.db`, łatwy backup.
- Migracja v2 dodaje `formula` bez utraty danych (ALTER TABLE).
- Wartości wierszy w JSON wymagają walidacji po stronie aplikacji (typ kolumny jest w `columns`).

## Alternatywy

- Pliki JSON per wiersz: brak transakcji i kaskad.
- Embedded KV (sled): brak SQL do agregatów i relacji.
