import type { ColumnType } from "./types";

export const COLUMN_TYPE_LABELS: Record<ColumnType, string> = {
	text: "Tekst",
	number: "Liczba",
	date: "Data",
	datetime: "Data i czas",
	boolean: "Tak/Nie",
	signature: "Podpis",
	formula: "Formuła",
};

export const COLUMN_TYPES: ColumnType[] = [
	"text",
	"number",
	"date",
	"datetime",
	"boolean",
	"signature",
	"formula",
];

/** Przykłady i wspierane funkcje formuł (pomoc w UI i README). */
export const FORMULA_HELP =
	'Przykłady: {{ile}} * 2 · SUM({{ile}}) · AVG({{ile}}) · MIN({{ile}}) · MAX({{ile}}) · COUNT({{ile}}) · ROUND({{ile}} / 3, 2) · {{imie}} + ". " + {{nazwisko}}';
