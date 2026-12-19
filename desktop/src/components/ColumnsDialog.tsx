import { useState } from "react";
import { ArrowDown, ArrowUp, Plus, Trash2 } from "lucide-react";
import { api } from "../api";
import { COLUMN_TYPES, COLUMN_TYPE_LABELS, FORMULA_HELP } from "../labels";
import type { Column, ColumnType } from "../types";
import { ConfirmDialog } from "./ui";
import type { ToastKind } from "./ui";

interface ColumnsDialogProps {
	columns: Column[];
	onChanged: () => Promise<void>;
	toast: (message: string, kind?: ToastKind) => void;
}

/** Zarządzanie kolumnami tabeli: dodawanie, zmiana nazwy i typu, kolejność, usuwanie. */
export function ColumnsDialog({
	columns,
	onChanged,
	toast,
}: ColumnsDialogProps) {
	const [newLabel, setNewLabel] = useState("");
	const [newType, setNewType] = useState<ColumnType>("text");
	const [newFormula, setNewFormula] = useState("");
	const [required, setRequired] = useState(false);
	const [busy, setBusy] = useState(false);
	const [toDelete, setToDelete] = useState<Column | null>(null);

	async function run(action: () => Promise<unknown>, success?: string) {
		setBusy(true);
		try {
			await action();
			await onChanged();
			if (success) toast(success, "success");
		} catch (error) {
			toast(String(error), "error");
		} finally {
			setBusy(false);
		}
	}

	async function addColumn() {
		if (!newLabel.trim()) return;
		await run(
			() =>
				api.addColumn(
					newLabel.trim(),
					newType,
					required,
					newType === "formula" ? newFormula : null,
				),
			`Dodano kolumnę „${newLabel.trim()}”.`,
		);
		setNewLabel("");
		setNewFormula("");
		setRequired(false);
	}

	async function move(index: number, direction: -1 | 1) {
		const target = index + direction;
		if (target < 0 || target >= columns.length) return;
		const ids = columns.map((column) => column.id);
		[ids[index], ids[target]] = [ids[target], ids[index]];
		await run(() => api.reorderColumns(ids));
	}

	return (
		<div className="flex flex-col gap-4">
			<div className="overflow-hidden rounded-lg border border-slate-200">
				<table className="w-full text-sm">
					<thead className="bg-slate-50 text-left text-xs uppercase tracking-wide text-slate-500">
						<tr>
							<th className="px-3 py-2">Nazwa</th>
							<th className="px-3 py-2">Typ</th>
							<th className="px-3 py-2">Wymagana</th>
							<th className="px-3 py-2">Kolejność</th>
							<th className="px-3 py-2" />
						</tr>
					</thead>
					<tbody>
						{columns.map((column, index) => (
							<ColumnRow
								key={column.id}
								column={column}
								index={index}
								count={columns.length}
								busy={busy}
								onMove={move}
								onDelete={() => setToDelete(column)}
								onSave={(patch) =>
									run(() => api.updateColumn(column.id, patch))
								}
								toast={toast}
							/>
						))}
					</tbody>
				</table>
			</div>

			<div className="rounded-lg border border-slate-200 bg-slate-50 p-3">
				<p className="mb-2 text-sm font-medium text-slate-700">Nowa kolumna</p>
				<div className="flex flex-wrap items-end gap-2">
					<div className="min-w-48 flex-1">
						<label className="label" htmlFor="new-column-label">
							Nazwa
						</label>
						<input
							id="new-column-label"
							className="field"
							value={newLabel}
							onChange={(event) => setNewLabel(event.target.value)}
							placeholder="np. Telefon"
							onKeyDown={(event) => {
								if (event.key === "Enter") void addColumn();
							}}
						/>
					</div>
					<div>
						<label className="label" htmlFor="new-column-type">
							Typ
						</label>
						<select
							id="new-column-type"
							className="field"
							value={newType}
							onChange={(event) => setNewType(event.target.value as ColumnType)}
						>
							{COLUMN_TYPES.map((type) => (
								<option key={type} value={type}>
									{COLUMN_TYPE_LABELS[type]}
								</option>
							))}
						</select>
					</div>
					<label className="flex items-center gap-1.5 pb-2 text-sm text-slate-600">
						<input
							type="checkbox"
							checked={required}
							onChange={(event) => setRequired(event.target.checked)}
						/>
						Wymagana
					</label>
					<button
						className="btn-primary"
						onClick={addColumn}
						disabled={busy || !newLabel.trim()}
					>
						<Plus className="h-4 w-4" /> Dodaj
					</button>
				</div>
				{newType === "formula" && (
					<div className="mt-2">
						<label className="label" htmlFor="new-column-formula">
							Formuła
						</label>
						<input
							id="new-column-formula"
							className="field font-mono text-xs"
							value={newFormula}
							onChange={(event) => setNewFormula(event.target.value)}
							placeholder="{{ile}} * 2"
						/>
						<p className="mt-1 text-xs text-slate-500">{FORMULA_HELP}</p>
					</div>
				)}
				<p className="mt-2 text-xs text-slate-500">
					Zmiana nazwy nie zmienia wewnętrznego klucza kolumny używanego w
					szablonach (np. {"{{imie}}"}).
				</p>
			</div>

			{toDelete && (
				<ConfirmDialog
					title="Usunąć kolumnę?"
					message={`Kolumna „${toDelete.label}” zostanie usunięta razem z jej wartościami i podpisami we wszystkich wierszach. Tej operacji nie można cofnąć.`}
					confirmLabel="Usuń kolumnę"
					danger
					onCancel={() => setToDelete(null)}
					onConfirm={async () => {
						const column = toDelete;
						setToDelete(null);
						await run(
							() => api.deleteColumn(column.id),
							"Kolumna została usunięta.",
						);
					}}
				/>
			)}
		</div>
	);
}

function ColumnRow({
	column,
	index,
	count,
	busy,
	onMove,
	onDelete,
	onSave,
	toast,
}: {
	column: Column;
	index: number;
	count: number;
	busy: boolean;
	onMove: (index: number, direction: -1 | 1) => Promise<void>;
	onDelete: () => void;
	onSave: (patch: {
		label?: string;
		colType?: ColumnType;
		required?: boolean;
		formula?: string;
	}) => Promise<void>;
	toast: (message: string, kind?: ToastKind) => void;
}) {
	const [label, setLabel] = useState(column.label);
	return (
		<tr className="border-t border-slate-200 bg-white">
			<td className="px-3 py-1.5">
				<input
					className="field"
					value={label}
					onChange={(event) => setLabel(event.target.value)}
					onBlur={() => {
						const trimmed = label.trim();
						if (trimmed && trimmed !== column.label) {
							void onSave({ label: trimmed });
						} else if (!trimmed) {
							setLabel(column.label);
							toast("Nazwa kolumny nie może być pusta.", "error");
						}
					}}
					onKeyDown={(event) => {
						if (event.key === "Enter")
							(event.target as HTMLInputElement).blur();
					}}
				/>
				{column.colType === "formula" && (
					<input
						className="field mt-1 font-mono text-xs"
						defaultValue={column.formula ?? ""}
						placeholder="{{ile}} * 2"
						onBlur={(event) => {
							const value = event.target.value.trim();
							if (value !== (column.formula ?? ""))
								void onSave({ formula: value });
						}}
						onKeyDown={(event) => {
							if (event.key === "Enter")
								(event.target as HTMLInputElement).blur();
						}}
					/>
				)}
			</td>
			<td className="px-3 py-1.5">
				<select
					className="field"
					value={column.colType}
					disabled={busy}
					onChange={(event) =>
						void onSave({ colType: event.target.value as ColumnType })
					}
				>
					{COLUMN_TYPES.map((type) => (
						<option key={type} value={type}>
							{COLUMN_TYPE_LABELS[type]}
						</option>
					))}
				</select>
			</td>
			<td className="px-3 py-1.5 text-center">
				<input
					type="checkbox"
					checked={column.required}
					disabled={busy}
					onChange={(event) => void onSave({ required: event.target.checked })}
				/>
			</td>
			<td className="px-3 py-1.5">
				<div className="flex gap-1">
					<button
						className="btn-ghost !p-1"
						onClick={() => void onMove(index, -1)}
						disabled={busy || index === 0}
						aria-label="W górę"
					>
						<ArrowUp className="h-3.5 w-3.5" />
					</button>
					<button
						className="btn-ghost !p-1"
						onClick={() => void onMove(index, 1)}
						disabled={busy || index === count - 1}
						aria-label="W dół"
					>
						<ArrowDown className="h-3.5 w-3.5" />
					</button>
				</div>
			</td>
			<td className="px-3 py-1.5 text-right">
				<button
					className="btn-ghost !p-1 text-red-600 hover:bg-red-50"
					onClick={onDelete}
					disabled={busy}
					aria-label="Usuń kolumnę"
				>
					<Trash2 className="h-4 w-4" />
				</button>
			</td>
		</tr>
	);
}
