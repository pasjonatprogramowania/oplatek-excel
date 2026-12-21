import { useMemo, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import {
	ArrowDown,
	ArrowUp,
	ChevronsUpDown,
	Download,
	Eraser,
	FileText,
	Plus,
	Search,
	SlidersHorizontal,
	Trash2,
	Upload,
} from "lucide-react";
import { api } from "../api";
import type { Column, RecordRow, TabletStatus, Template } from "../types";
import { CellEditor } from "./CellEditor";
import { ColumnsDialog } from "./ColumnsDialog";
import { ImportWizard } from "./ImportWizard";
import { ConfirmDialog, Modal } from "./ui";
import type { ToastKind } from "./ui";

interface DataTableProps {
	columns: Column[];
	records: RecordRow[];
	templates: Template[];
	tabletStatus: TabletStatus;
	toast: (message: string, kind?: ToastKind) => void;
	onRecordUpdated: (record: RecordRow) => void;
	onReload: () => Promise<void>;
	onColumnsChanged: () => Promise<void>;
}

function cellText(record: RecordRow, column: Column): string {
	if (column.colType === "signature") {
		return record.signatures[column.id] ? "podpisano" : "";
	}
	const value = record.values[column.id];
	if (value === null || value === undefined) return "";
	if (typeof value === "boolean") return value ? "tak" : "nie";
	return String(value);
}

function recordName(record: RecordRow, columns: Column[]): string {
	const parts = columns
		.filter((column) => column.colType === "text")
		.map((column) => cellText(record, column).trim())
		.filter(Boolean)
		.slice(0, 2);
	return parts.join(" ") || "wiersz";
}

function safeFilePart(value: string): string {
	return (
		value
			.replace(/[^\p{L}\p{N} -]+/gu, "")
			.trim()
			.replace(/\s+/g, "-") || "wiersz"
	);
}

type SummaryOp = "suma" | "srednia" | "licz" | "puste" | "min" | "maks";

const SUMMARY_LABELS: Record<SummaryOp, string> = {
	suma: "Suma",
	srednia: "Średnia",
	licz: "Licz",
	puste: "Puste",
	min: "Min",
	maks: "Maks",
};

function defaultSummaryOp(column: Column): SummaryOp {
	return column.colType === "number" ? "suma" : "licz";
}

interface ColumnSummary {
	value: string;
	count: number;
	empty: number;
}

/** Podsumowanie kolumny dla widocznych wierszy (jak pasek stanu w Excelu). */
function summarize(
	records: RecordRow[],
	column: Column,
	op: SummaryOp,
): ColumnSummary {
	const numbers: number[] = [];
	let count = 0;
	for (const record of records) {
		if (column.colType === "signature") {
			if (record.signatures[column.id]) count += 1;
			continue;
		}
		const raw = record.values[column.id];
		if (raw === null || raw === undefined || String(raw).trim() === "")
			continue;
		count += 1;
		const parsed =
			typeof raw === "number" ? raw : Number(String(raw).replace(",", "."));
		if (!Number.isNaN(parsed)) numbers.push(parsed);
	}
	const empty = records.length - count;
	const format = (value: number) =>
		new Intl.NumberFormat("pl-PL", { maximumFractionDigits: 2 }).format(value);
	const sum = numbers.reduce((total, value) => total + value, 0);
	switch (op) {
		case "suma":
			return { value: numbers.length ? format(sum) : "—", count, empty };
		case "srednia":
			return {
				value: numbers.length ? format(sum / numbers.length) : "—",
				count,
				empty,
			};
		case "min":
			return {
				value: numbers.length ? format(Math.min(...numbers)) : "—",
				count,
				empty,
			};
		case "maks":
			return {
				value: numbers.length ? format(Math.max(...numbers)) : "—",
				count,
				empty,
			};
		case "licz":
			return { value: String(count), count, empty };
		case "puste":
			return { value: String(empty), count, empty };
	}
}

/** Główny widok tabeli danych (Excel-like). */
export function DataTable({
	columns,
	records,
	templates,
	tabletStatus,
	toast,
	onRecordUpdated,
	onReload,
	onColumnsChanged,
}: DataTableProps) {
	const [search, setSearch] = useState("");
	const [sort, setSort] = useState<{
		columnId: string;
		direction: "asc" | "desc";
	} | null>(null);
	const [showColumns, setShowColumns] = useState(false);
	const [showImport, setShowImport] = useState(false);
	const [showExport, setShowExport] = useState(false);
	const [toDelete, setToDelete] = useState<RecordRow | null>(null);
	const [clearAll, setClearAll] = useState(false);
	const [pdfDialog, setPdfDialog] = useState<{
		scope: "row" | "all";
		recordId: string | null;
	} | null>(null);
	const [pdfTemplateId, setPdfTemplateId] = useState(templates[0]?.id ?? "");
	const [openAfterSave, setOpenAfterSave] = useState(true);
	const [busy, setBusy] = useState(false);
	const [summaryOps, setSummaryOps] = useState<Record<string, SummaryOp>>({});

	const visibleRecords = useMemo(() => {
		const query = search.trim().toLowerCase();
		let rows = records;
		if (query) {
			rows = rows.filter((record) =>
				columns.some((column) =>
					cellText(record, column).toLowerCase().includes(query),
				),
			);
		}
		if (sort) {
			const column = columns.find((item) => item.id === sort.columnId);
			if (column) {
				rows = [...rows].sort((a, b) => {
					const av = cellText(a, column);
					const bv = cellText(b, column);
					const an = Number(av.replace(",", "."));
					const bn = Number(bv.replace(",", "."));
					const compare =
						av !== "" && bv !== "" && !Number.isNaN(an) && !Number.isNaN(bn)
							? an - bn
							: av.localeCompare(bv, "pl");
					return sort.direction === "asc" ? compare : -compare;
				});
			}
		}
		return rows;
	}, [records, columns, search, sort]);

	function navigate(cellId: string, direction: "up" | "down") {
		const [recordId, columnId] = cellId.split(":");
		const rowIndex = visibleRecords.findIndex(
			(record) => record.id === recordId,
		);
		const columnIndex = columns.findIndex((column) => column.id === columnId);
		if (rowIndex < 0 || columnIndex < 0) return;
		const nextRow = direction === "down" ? rowIndex + 1 : rowIndex - 1;
		if (nextRow < 0 || nextRow >= visibleRecords.length) return;
		const nextColumn = columns[columnIndex];
		const element = document.getElementById(
			`cell-${visibleRecords[nextRow].id}-${nextColumn.id}`,
		);
		(element as HTMLInputElement | null)?.focus();
	}

	async function addRow() {
		try {
			await api.createRecord();
			await onReload();
		} catch (error) {
			toast(String(error), "error");
		}
	}

	async function deleteRow() {
		if (!toDelete) return;
		const record = toDelete;
		setToDelete(null);
		try {
			await api.deleteRecord(record.id);
			await onReload();
			toast("Wiersz został usunięty.", "success");
		} catch (error) {
			toast(String(error), "error");
		}
	}

	async function toggleDone(record: RecordRow) {
		try {
			const updated = await api.setRecordDone(record.id, !record.done);
			onRecordUpdated(updated);
		} catch (error) {
			toast(String(error), "error");
		}
	}

	async function clearAllSignatures() {
		setClearAll(false);
		try {
			const count = await api.clearAllSignatures();
			await onReload();
			toast(`Wyczyszczono podpisy: ${count}.`, "success");
		} catch (error) {
			toast(String(error), "error");
		}
	}

	async function exportXlsx(embed: boolean) {
		setShowExport(false);
		try {
			const path = await save({
				defaultPath: embed ? "oplatek-z-podpisami.xlsx" : "oplatek.xlsx",
				filters: [{ name: "Excel", extensions: ["xlsx"] }],
			});
			if (!path) return;
			setBusy(true);
			const summary = await api.exportXlsx(path, embed);
			toast(
				`Zapisano ${summary.rows} wierszy (${summary.embeddedSignatures} podpisów) do ${summary.path}.`,
				"success",
			);
		} catch (error) {
			toast(String(error), "error");
		} finally {
			setBusy(false);
		}
	}

	async function exportCsv() {
		setShowExport(false);
		try {
			const path = await save({
				defaultPath: "oplatek.csv",
				filters: [{ name: "CSV", extensions: ["csv"] }],
			});
			if (!path) return;
			setBusy(true);
			const summary = await api.exportCsv(path);
			toast(`Zapisano ${summary.rows} wierszy do ${summary.path}.`, "success");
		} catch (error) {
			toast(String(error), "error");
		} finally {
			setBusy(false);
		}
	}

	async function generatePdf() {
		if (!pdfDialog) return;
		const record = pdfDialog.recordId
			? records.find((item) => item.id === pdfDialog.recordId)
			: undefined;
		try {
			const template = templates.find((item) => item.id === pdfTemplateId);
			const path = await save({
				defaultPath:
					pdfDialog.scope === "row" && record
						? `oplatek-${safeFilePart(recordName(record, columns))}.pdf`
						: "oplatek-dokument.pdf",
				filters: [{ name: "PDF", extensions: ["pdf"] }],
			});
			if (!path) return;
			setBusy(true);
			const summary = await api.generatePdf(
				pdfDialog.scope === "row" ? pdfDialog.recordId : null,
				pdfTemplateId,
				path,
			);
			toast(
				`Zapisano PDF (${template?.name ?? "szablon"}) do ${summary.path}.`,
				"success",
			);
			setPdfDialog(null);
			if (openAfterSave) {
				await openPath(path);
			}
		} catch (error) {
			toast(String(error), "error");
		} finally {
			setBusy(false);
		}
	}

	return (
		<div className="flex h-full flex-col gap-3 p-4">
			<div className="flex flex-wrap items-center gap-2">
				<div className="relative">
					<Search className="pointer-events-none absolute left-2 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
					<input
						className="field w-64 pl-8"
						placeholder="Szukaj w tabeli…"
						value={search}
						onChange={(event) => setSearch(event.target.value)}
					/>
				</div>
				<div className="mx-1 h-5 w-px bg-slate-300" />
				<button className="btn-primary" onClick={addRow}>
					<Plus className="h-4 w-4" /> Dodaj wiersz
				</button>
				<button className="btn-secondary" onClick={() => setShowColumns(true)}>
					<SlidersHorizontal className="h-4 w-4" /> Kolumny
				</button>
				<button className="btn-secondary" onClick={() => setShowImport(true)}>
					<Upload className="h-4 w-4" /> Import
				</button>
				<div className="relative">
					<button
						className="btn-secondary"
						onClick={() => setShowExport((value) => !value)}
					>
						<Download className="h-4 w-4" /> Eksport
					</button>
					{showExport && (
						<>
							<div
								className="fixed inset-0 z-10"
								onClick={() => setShowExport(false)}
							/>
							<div className="absolute right-0 z-20 mt-1 w-64 overflow-hidden rounded-md border border-slate-200 bg-white py-1 shadow-lg">
								<button
									className="block w-full px-3 py-2 text-left text-sm hover:bg-slate-50"
									onClick={() => void exportXlsx(true)}
								>
									Eksport .xlsx z podpisami (obrazy)
								</button>
								<button
									className="block w-full px-3 py-2 text-left text-sm hover:bg-slate-50"
									onClick={() => void exportXlsx(false)}
								>
									Eksport .xlsx (status podpisu tekstem)
								</button>
								<button
									className="block w-full px-3 py-2 text-left text-sm hover:bg-slate-50"
									onClick={() => void exportCsv()}
								>
									Eksport .csv
								</button>
							</div>
						</>
					)}
				</div>
				<button
					className="btn-secondary"
					onClick={() =>
						setPdfDialog(
							(current) => current ?? { scope: "all", recordId: null },
						)
					}
				>
					<FileText className="h-4 w-4" /> Dokument PDF
				</button>
				<button
					className="btn-secondary text-red-700 hover:bg-red-50"
					onClick={() => setClearAll(true)}
				>
					<Eraser className="h-4 w-4" /> Wyczyść podpisy
				</button>
				<div className="ml-auto text-sm text-slate-500">
					{visibleRecords.length} z {records.length} wierszy
					{busy && <span className="ml-2 text-slate-400">zapisywanie…</span>}
				</div>
			</div>

			<div className="min-h-0 flex-1 overflow-auto rounded-lg border border-slate-200 bg-white">
				<table className="w-full border-collapse text-sm">
					<thead className="sticky top-0 z-10 bg-slate-50">
						<tr>
							<th className="w-10 border-b border-slate-200 px-2 py-2 text-left text-xs font-medium text-slate-400">
								#
							</th>
							{columns.map((column) => (
								<th
									key={column.id}
									className="min-w-44 cursor-pointer border-b border-slate-200 px-2 py-2 text-left text-xs font-semibold uppercase tracking-wide text-slate-600 hover:bg-slate-100"
									onClick={() =>
										setSort((current) =>
											current?.columnId === column.id
												? {
														columnId: column.id,
														direction:
															current.direction === "asc" ? "desc" : "asc",
													}
												: { columnId: column.id, direction: "asc" },
										)
									}
								>
									<span className="flex items-center gap-1">
										{column.label}
										{sort?.columnId === column.id ? (
											sort.direction === "asc" ? (
												<ArrowUp className="h-3 w-3" />
											) : (
												<ArrowDown className="h-3 w-3" />
											)
										) : (
											<ChevronsUpDown className="h-3 w-3 text-slate-300" />
										)}
									</span>
								</th>
							))}
							<th className="w-24 border-b border-slate-200 px-2 py-2 text-right text-xs font-medium text-slate-400">
								Akcje
							</th>
						</tr>
					</thead>
					<tbody>
						{visibleRecords.length === 0 && (
							<tr>
								<td
									colSpan={columns.length + 2}
									className="px-4 py-16 text-center text-slate-500"
								>
									{records.length === 0
										? "Brak wierszy. Kliknij „Dodaj wiersz”, aby zacząć."
										: "Brak wyników dla wyszukiwania."}
								</td>
							</tr>
						)}
						{visibleRecords.map((record, rowIndex) => (
							<tr
								key={record.id}
								className={`group hover:bg-slate-50/60 ${record.done ? "opacity-60" : ""}`}
							>
								<td className="border-b border-slate-100 px-2 py-1.5 text-xs text-slate-400">
									<span className="flex items-center gap-1.5">
										<input
											type="checkbox"
											className="h-3.5 w-3.5 cursor-pointer accent-emerald-600"
											checked={record.done}
											title={
												record.done
													? "Przywróć wiersz"
													: "Oznacz jako ukończony"
											}
											aria-label={
												record.done
													? "Przywróć wiersz"
													: "Oznacz jako ukończony"
											}
											onChange={() => void toggleDone(record)}
										/>
										{rowIndex + 1}
									</span>
								</td>
								{columns.map((column) => (
									<td
										key={column.id}
										className={`border-b border-slate-100 px-2 py-1.5 align-middle ${record.done ? "line-through" : ""}`}
									>
										<CellEditor
											column={column}
											record={record}
											cellId={`${record.id}:${column.id}`}
											tabletStatus={tabletStatus}
											toast={toast}
											onRecordUpdated={onRecordUpdated}
											onReload={onReload}
											onNavigate={navigate}
										/>
									</td>
								))}
								<td className="border-b border-slate-100 px-2 py-1.5 text-right">
									<div className="flex justify-end gap-1 opacity-60 transition-opacity group-hover:opacity-100">
										<button
											className="btn-ghost !p-1"
											title="Generuj PDF"
											onClick={() => {
												setPdfDialog({ scope: "row", recordId: record.id });
												setPdfTemplateId(
													(current) => current || templates[0]?.id || "",
												);
											}}
										>
											<FileText className="h-4 w-4" />
										</button>
										<button
											className="btn-ghost !p-1 text-red-600 hover:bg-red-50"
											title="Usuń wiersz"
											onClick={() => setToDelete(record)}
										>
											<Trash2 className="h-4 w-4" />
										</button>
									</div>
								</td>
							</tr>
						))}
					</tbody>
					<tfoot>
						<tr>
							<td className="sticky bottom-0 z-10 border-t border-slate-200 bg-slate-50 px-2 py-1 text-xs text-slate-400">
								Σ
							</td>
							{columns.map((column) => {
								const op = summaryOps[column.id] ?? defaultSummaryOp(column);
								const stats = summarize(visibleRecords, column, op);
								const options: SummaryOp[] =
									column.colType === "number"
										? ["suma", "srednia", "licz", "puste", "min", "maks"]
										: ["licz", "puste"];
								return (
									<td
										key={column.id}
										className="sticky bottom-0 z-10 border-t border-slate-200 bg-slate-50 px-2 py-1"
									>
										<div className="flex items-center gap-1">
											<select
												className="rounded border border-slate-300 bg-white px-1 py-0.5 text-[11px] text-slate-600"
												value={op}
												onChange={(event) =>
													setSummaryOps((current) => ({
														...current,
														[column.id]: event.target.value as SummaryOp,
													}))
												}
												aria-label={`Podsumowanie kolumny ${column.label}`}
											>
												{options.map((option) => (
													<option key={option} value={option}>
														{SUMMARY_LABELS[option]}
													</option>
												))}
											</select>
											<span className="truncate text-xs font-semibold text-slate-800">
												{stats.value}
											</span>
										</div>
									</td>
								);
							})}
							<td className="sticky bottom-0 z-10 border-t border-slate-200 bg-slate-50 px-2 py-1 text-right text-[11px] text-slate-400">
								{visibleRecords.length} wierszy
							</td>
						</tr>
					</tfoot>
				</table>
			</div>

			<p className="text-xs text-slate-400">
				Nawigacja: Tab przechodzi w prawo, Enter zatwierdza i przechodzi w dół,
				Shift+Enter w górę, Esc anuluje edycję.
			</p>

			{showColumns && (
				<Modal
					title="Kolumny tabeli"
					onClose={() => setShowColumns(false)}
					wide
				>
					<ColumnsDialog
						columns={columns}
						onChanged={onColumnsChanged}
						toast={toast}
					/>
				</Modal>
			)}
			{showImport && (
				<Modal title="Import danych" onClose={() => setShowImport(false)} wide>
					<ImportWizard columns={columns} onImported={onReload} toast={toast} />
				</Modal>
			)}
			{pdfDialog && (
				<Modal title="Generuj PDF" onClose={() => setPdfDialog(null)}>
					<div className="flex flex-col gap-4">
						<div className="flex flex-wrap items-center gap-4 text-sm text-slate-600">
							<label className="flex items-center gap-2">
								<input
									type="radio"
									checked={pdfDialog.scope === "all"}
									onChange={() =>
										setPdfDialog({ scope: "all", recordId: pdfDialog.recordId })
									}
								/>
								Wszystkie wiersze ({records.length}) — jeden PDF, wiersz na
								stronę
							</label>
							<label className="flex items-center gap-2">
								<input
									type="radio"
									checked={pdfDialog.scope === "row"}
									disabled={!pdfDialog.recordId}
									onChange={() =>
										setPdfDialog({ scope: "row", recordId: pdfDialog.recordId })
									}
								/>
								Wybrany wiersz
							</label>
						</div>
						{pdfDialog.scope === "row" && pdfDialog.recordId && (
							<p className="text-sm text-slate-600">
								Wiersz:{" "}
								<strong>
									{recordName(
										records.find((item) => item.id === pdfDialog.recordId)!,
										columns,
									)}
								</strong>
							</p>
						)}
						<div>
							<label className="label" htmlFor="pdf-template">
								Szablon dokumentu
							</label>
							<select
								id="pdf-template"
								className="field"
								value={pdfTemplateId}
								onChange={(event) => setPdfTemplateId(event.target.value)}
							>
								{templates.map((template) => (
									<option key={template.id} value={template.id}>
										{template.name}
									</option>
								))}
							</select>
						</div>
						<label className="flex items-center gap-2 text-sm text-slate-600">
							<input
								type="checkbox"
								checked={openAfterSave}
								onChange={(event) => setOpenAfterSave(event.target.checked)}
							/>
							Otwórz PDF po zapisaniu
						</label>
						<div className="flex justify-end gap-2">
							<button
								className="btn-secondary"
								onClick={() => setPdfDialog(null)}
							>
								Anuluj
							</button>
							<button
								className="btn-primary"
								onClick={generatePdf}
								disabled={busy || !pdfTemplateId}
							>
								<FileText className="h-4 w-4" /> Zapisz PDF…
							</button>
						</div>
					</div>
				</Modal>
			)}
			{toDelete && (
				<ConfirmDialog
					title="Usunąć wiersz?"
					message={`Wiersz „${recordName(toDelete, columns)}” zostanie usunięty razem z podpisami. Tej operacji nie można cofnąć.`}
					confirmLabel="Usuń wiersz"
					danger
					onCancel={() => setToDelete(null)}
					onConfirm={deleteRow}
				/>
			)}
			{clearAll && (
				<ConfirmDialog
					title="Wyczyścić wszystkie podpisy?"
					message="Wszystkie zapisane podpisy we wszystkich wierszach zostaną usunięte. Wartości tekstowe pozostaną bez zmian."
					confirmLabel="Wyczyść podpisy"
					danger
					onCancel={() => setClearAll(false)}
					onConfirm={clearAllSignatures}
				/>
			)}
		</div>
	);
}
