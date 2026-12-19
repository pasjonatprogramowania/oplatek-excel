# PRODUCT.md

## Produkt

**Katalog opłatka** - biurowy system ewidencji wydanego opłatka z podpisem odbiorcy. Dwie aplikacje: desktop (Windows) i tablet (pad podpisu). Marka: „Każdy opłatek ma swoje potwierdzenie”.

## Kim są użytkownicy

- **Osoba wydająca** (parafia, kancelaria, biuro): szybko dodaje wiersze, wpisuje dane, prosi o podpis, generuje potwierdzenie PDF.
- **Odbiorca**: składa podpis na tablecie, bez dotykania komputera.
- **Administrator**: zarządza kolumnami, szablonami dokumentów, połączeniem i kopią bazy.

## Zadanie główne (job to be done)

„Zapiszę, komu wydałem opłatek i ile, zbierzę jego podpis i wydrukuję potwierdzenie - bez papierowego zeszytu i bez wpisywania danych dwa razy.”

## Zasady produktu

1. Wszystko działa offline w sieci lokalnej; dane nie opuszczają komputera.
2. Tabela zachowuje się jak arkusz (dynamiczne kolumny, formuły), ale dokument jest składany z bloków, nie z ręcznego kodu.
3. Podpis jest powiązany z konkretnym wierszem i kolumną do ręcznego wyczyszczenia.
4. Dokument potwierdzenia musi być generowany deterministycznie, z polskimi znakami, bez zewnętrznych programów.

## Zakres MVP (zrealizowany)

- Tabela dynamiczna + import/eksport XLSX/CSV + formuły podstawowe.
- Parowanie QR, serwer LAN, pad podpisu na tablecie, powiadomienia.
- Kreator szablonu (bloki, podgląd, inspektor) i PDF.
- Dokumentacja: README, protokół, ADR, testy, CI.

## Poza zakresem MVP

- Chmura, konta, synchronizacja wielu komputerów.
- Podpis kryptograficzny/certyfikat, drukowanie systemowe z UI, wersja iOS zweryfikowana w CI.
- Języki inne niż polski.

## Założenia

PRODUCT.md powstał bez wywiadu z użytkownikiem (polecenie „autonomicznie”); powyższe role, obietnica i zakres zostały wywnioskowane z dostarczonego briefu. Jeśli któraś rola lub zasada jest nieaktualna - poprawka jest jedną edycją tego pliku.
