import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FileSpreadsheet, FolderOpen, Upload } from "lucide-react";
import { api } from "../api";
import { COLUMN_TYPES, COLUMN_TYPE_LABELS } from "../labels";
import type {
	Column,
	ColumnMapping,
	ColumnType,
	ImportPreview,
	ImportTarget,
} from "../types";
import type { ToastKind } from "./ui";

interface ImportWizardProps {
	columns: Column[];
	onImported: () => Promise<void>;
	toast: (message: string, kind?: ToastKind) => void;
}

interface MappingDraft {
	mode: "existing" | "new" | "skip";
	columnId: string;
	label: string;
	colType: ColumnType;
}

/** Kreator importu .xlsx/.csv z mapowaniem kolumn pliku na kolumny tabeli. */
export function ImportWizard({
	columns,
	onImported,
	toast,
}: ImportWizardProps) {
	const [path, setPath] = useState<string | null>(null);
	const [preview, setPreview] = useState<ImportPreview | null>(null);
	const [drafts, setDrafts] = useState<MappingDraft[]>([]);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);

	async function chooseFile() {
		setError(null);
		try {
			const selected = await open({
				multiple: false,
				directory: false,
				filters: [
					{ name: "Excel", extensions: ["xlsx", "xlsm", "xls"] },
					{ name: "CSV", extensions: ["csv"] },
				],
			});
			if (typeof selected !== "string") return;
			setBusy(true);
			const result = await api.importPreview(selected);
			setPath(selected);
			setPreview(result);
			setDrafts(
				result.fileColumns.map((fileColumn, index) => {
					const suggested = result.suggestedMapping[index];
					const existing = suggested
						? columns.find((column) => column.id === suggested)
						: undefined;
					return {
						mode: existing ? "existing" : "new",
						columnId: existing?.id ?? columns[0]?.id ?? "",
						label: fileColumn,
						colType: "text" as ColumnType,
					};
				}),
			);
		} catch (err) {
			setError(String(err));
			setPreview(null);
			setPath(null);
		} finally {
			setBusy(false);
		}
	}

	function updateDraft(index: number, patch: Partial<MappingDraft>) {
		setDrafts((items) =>
			items.map((item, i) => (i === index ? { ...item, ...patch } : item)),
		);
	}

	async function apply() {
		if (!path || !preview) return;
		const mappings: ColumnMapping[] = [];
		drafts.forEach((draft, index) => {
			const fileColumn = preview.fileColumns[index];
			let target: ImportTarget;
			if (draft.mode === "skip") {
				target = { kind: "skip" };
			} else if (draft.mode === "existing") {
				if (!draft.columnId) return;
				target = { kind: "existing", columnId: draft.columnId };
			} else {
				if (!draft.label.trim()) return;
				target = {
					kind: "new",
					label: draft.label.trim(),
					colType: draft.colType,
				};
			}
			mappings.push({ fileColumn, target });
		});
		setBusy(true);
		setError(null);
		try {
			const summary = await api.importApply(path, mappings);
			toast(
				`Zaimportowano ${summary.importedRows} wierszy` +
					(summary.createdColumns > 0
						? `, utworzono ${summary.createdColumns} kolumn`
						: "") +
					(summary.skippedColumns > 0
						? `, pominięto ${summary.skippedColumns} kolumn`
						: "") +
					".",
				"success",
			);
			await onImported();
			setPreview(null);
			setPath(null);
		} catch (err) {
			setError(String(err));
		} finally {
			setBusy(false);
		}
	}

	return (
		<div className="flex flex-col gap-4">
			<div className="flex items-center gap-2">
				<button className="btn-secondary" onClick={chooseFile} disabled={busy}>
					<FolderOpen className="h-4 w-4" /> Wybierz plik .xlsx lub .csv
				</button>
				{path && (
					<span className="flex min-w-0 items-center gap-1 text-sm text-slate-600">
						<FileSpreadsheet className="h-4 w-4 shrink-0 text-emerald-600" />
						<span className="truncate">{path}</span>
					</span>
				)}
			</div>

			{error && (
				<div
					className="rounded-md border border-red-300 bg-red-50 px-3 py-2 text-sm text-red-800"
					role="alert"
				>
					{error}
				</div>
			)}

			{preview && (
				<>
					<p className="text-sm text-slate-600">
						Znaleziono <strong>{preview.rowsCount}</strong> wierszy danych i{" "}
						{preview.fileColumns.length} kolumn w pliku. Dopasuj kolumny pliku
						do tabeli:
					</p>
					<div className="overflow-hidden rounded-lg border border-slate-200">
						<table className="w-full text-sm">
							<thead className="bg-slate-50 text-left text-xs uppercase tracking-wide text-slate-500">
								<tr>
									<th className="px-3 py-2">Kolumna w pliku</th>
									<th className="px-3 py-2">Przykład</th>
									<th className="px-3 py-2">W tabeli</th>
								</tr>
							</thead>
							<tbody>
								{preview.fileColumns.map((fileColumn, index) => {
									const draft = drafts[index];
									return (
										<tr
											key={fileColumn + index}
											className="border-t border-slate-200 bg-white align-top"
										>
											<td className="px-3 py-2 font-medium text-slate-800">
												{fileColumn}
											</td>
											<td
												className="max-w-48 truncate px-3 py-2 text-slate-500"
												title={preview.sampleRows[0]?.[index] ?? ""}
											>
												{preview.sampleRows[0]?.[index] ?? "—"}
											</td>
											<td className="px-3 py-2">
												<div className="flex flex-wrap items-center gap-2">
													<select
														className="field w-44"
														value={
															draft.mode === "existing"
																? `existing:${draft.columnId}`
																: draft.mode === "new"
																	? "__new"
																	: "__skip"
														}
														onChange={(event) => {
															const value = event.target.value;
															if (value === "__new")
																updateDraft(index, { mode: "new" });
															else if (value === "__skip")
																updateDraft(index, { mode: "skip" });
															else
																updateDraft(index, {
																	mode: "existing",
																	columnId: value.slice("existing:".length),
																});
														}}
													>
														{columns.map((column) => (
															<option
																key={column.id}
																value={`existing:${column.id}`}
															>
																{column.label} (
																{COLUMN_TYPE_LABELS[column.colType]})
															</option>
														))}
														<option value="__new">Nowa kolumna…</option>
														<option value="__skip">Pomiń</option>
													</select>
													{draft.mode === "new" && (
														<>
															<input
																className="field w-40"
																value={draft.label}
																onChange={(event) =>
																	updateDraft(index, {
																		label: event.target.value,
																	})
																}
																placeholder="Nazwa kolumny"
															/>
															<select
																className="field w-32"
																value={draft.colType}
																onChange={(event) =>
																	updateDraft(index, {
																		colType: event.target.value as ColumnType,
																	})
																}
															>
																{COLUMN_TYPES.map((type) => (
																	<option key={type} value={type}>
																		{COLUMN_TYPE_LABELS[type]}
																	</option>
																))}
															</select>
														</>
													)}
												</div>
											</td>
										</tr>
									);
								})}
							</tbody>
						</table>
					</div>
					<div className="flex justify-end gap-2">
						<button
							className="btn-secondary"
							onClick={() => {
								setPreview(null);
								setPath(null);
							}}
							disabled={busy}
						>
							Anuluj
						</button>
						<button className="btn-primary" onClick={apply} disabled={busy}>
							<Upload className="h-4 w-4" /> Importuj {preview.rowsCount}{" "}
							wierszy
						</button>
					</div>
				</>
			)}
			{busy && <p className="text-sm text-slate-500">Przetwarzanie pliku…</p>}
		</div>
	);
}
