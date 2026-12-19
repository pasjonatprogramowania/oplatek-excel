# ADR 0001: Monorepo i wspólny kontrakt WebSocket

- **Status:** zaakceptowany
- **Data:** 2026-12-19

## Kontekst

System składa się z aplikacji desktopowej (Rust/Tauri) i tabletowej (Flutter), które muszą wymieniać podpisy w sieci lokalnej. Trzy osobne repozytoria utrudniają utrzymanie spójnego kontraktu i zmian „w poprzek” platform.

## Decyzja

Jedno monorepo: `protocol/`, `desktop/`, `tablet/`, `scripts/`. Źródłem prawdy komunikacji jest `protocol/schema.json` (JSON Schema, wersja 1), a typy w Rust (`protocol.rs`, tagged union `#[serde(tag = "type")]`) i Darcie (`protocol.dart`, klasy sealed) są jego lustrzanymi implementacjami. Każda zmiana kontraktu wymaga aktualizacji schematu, obu typów i testów serializacji.

## Konsekwencje

- Jedna wersja protokołu dla obu aplikacji, łatwy przegląd zmian w jednym PR.
- `protocol_version` w `AUTH_OK` pozwala odrzucić niezgodnego klienta.
- Cięższe repo (Rust + Flutter + Node) i wolniejsze pierwsze klonowanie.

## Alternatywy

- Osobne repozytoria: prostsze CI per projekt, ale rozjeżdżające się wersje protokołu.
- Wspólny pakiet npm/Dart generowany z protobufów: nadmiar dla 11 typów wiadomości JSON.
