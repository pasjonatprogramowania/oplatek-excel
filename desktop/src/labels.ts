import type { ColumnType } from "./types";

export const COLUMN_TYPE_LABELS: Record<ColumnType, string> = {
	text: "Tekst",
	number: "Liczba",
	date: "Data",
	datetime: "Data i czas",
	boolean: "Tak/Nie",
	signature: "Podpis",
};

export const COLUMN_TYPES: ColumnType[] = [
	"text",
	"number",
	"date",
	"datetime",
	"boolean",
	"signature",
];
