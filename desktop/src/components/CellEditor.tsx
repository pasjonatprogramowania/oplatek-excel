import { useRef, useState } from "react";
import {
	CalendarDays,
	Check,
	Clock,
	Eraser,
	Eye,
	Loader2,
	Minus,
	PenLine,
	Plus,
	X,
} from "lucide-react";
import { api } from "../api";
import type { Column, RecordRow, TabletStatus } from "../types";
import { Modal } from "./ui";
import type { ToastKind } from "./ui";

interface CellEditorProps {
	column: Column;
	record: RecordRow;
	cellId: string;
	tabletStatus: TabletStatus;
	toast: (message: string, kind?: ToastKind) => void;
	onRecordUpdated: (record: RecordRow) => void;
	onReload: () => Promise<void>;
	onNavigate: (cellId: string, direction: "up" | "down") => void;
}

function asText(value: unknown): string {
	if (value === null || value === undefined) return "";
	if (typeof value === "boolean") return value ? "tak" : "nie";
	return String(value);
}

/** Komórka tabeli z edycją inline i nawigacją klawiaturą (Enter/Shift+Enter w pionie, Tab w poziomie). */
export function CellEditor({
	column,
	record,
	cellId,
	tabletStatus,
	toast,
	onRecordUpdated,
	onReload,
	onNavigate,
}: CellEditorProps) {
	const original = useRef(asText(record.values[column.id]));
	const [draft, setDraft] = useState(original.current);
	const [saving, setSaving] = useState(false);
	// `saving` state is stale within the same tick; this ref guards concurrent commits.
	const savingRef = useRef(false);
	const queuedRef = useRef<string | null>(null);
	const [preview, setPreview] = useState(false);
	const inputId = `cell-${cellId.replace(":", "-")}`;

	const signature = record.signatures[column.id];
	const pending = tabletStatus.pendingRequest;
	const isPendingHere =
		pending?.recordId === record.id && pending?.columnId === column.id;

	async function commit(nextRaw?: string) {
		const next = nextRaw ?? draft;
		if (next === original.current) return;
		if (savingRef.current) {
			queuedRef.current = next;
			return;
		}
		savingRef.current = true;
		setSaving(true);
		try {
			let payload: unknown = next;
			if (column.colType === "number") {
				if (next.trim() === "") {
					payload = null;
				} else {
					const parsed = Number(next.replace(",", "."));
					if (Number.isNaN(parsed)) throw new Error("Podaj poprawną liczbę.");
					payload = parsed;
				}
			}
			if (next.trim() === "" && column.colType !== "number") payload = null;
			const updated = await api.updateRecord(record.id, {
				[column.id]: payload,
			});
			original.current = next;
			onRecordUpdated(updated);
		} catch (error) {
			toast(String(error), "error");
			setDraft(original.current);
		} finally {
			savingRef.current = false;
			setSaving(false);
			const queued = queuedRef.current;
			queuedRef.current = null;
			// Re-run the latest value queued while saving (e.g. spinner clicks),
			// but never retry the value that just failed or was already saved.
			if (queued !== null && queued !== original.current && queued !== next) {
				void commit(queued);
			}
		}
	}

	async function requestSignature() {
		try {
			await api.requestSignature(record.id, column.id);
		} catch (error) {
			toast(String(error), "error");
		}
	}

	async function cancelRequest() {
		try {
			await api.cancelSignatureRequest();
		} catch (error) {
			toast(String(error), "error");
		}
	}

	async function clearSignature() {
		try {
			await api.clearSignature(record.id, column.id);
			await onReload();
		} catch (error) {
			toast(String(error), "error");
		}
	}

	function onKeyDown(event: React.KeyboardEvent<HTMLInputElement>) {
		if (event.key === "Enter") {
			event.preventDefault();
			void commit();
			onNavigate(cellId, event.shiftKey ? "up" : "down");
		} else if (event.key === "Escape") {
			setDraft(original.current);
			(event.target as HTMLElement).blur();
		}
	}

	if (column.colType === "formula") {
		const value = asText(record.values[column.id]);
		return (
			<div
				className="rounded bg-slate-50 px-2 py-1.5 text-sm text-slate-700"
				title={
					column.formula ? `Formuła: ${column.formula}` : "Kolumna formuły"
				}
			>
				{value || <span className="text-slate-300">…</span>}
			</div>
		);
	}

	if (column.colType === "signature") {
		return (
			<div className="flex min-h-[40px] items-center gap-2">
				{signature ? (
					<>
						<button
							className="group relative h-9 w-20 shrink-0 overflow-hidden rounded border border-slate-200 bg-white signature-preview"
							onClick={() => setPreview(true)}
							title="Pokaż podpis"
						>
							<img
								src={signature.dataUrl}
								alt="Podpis"
								className="h-full w-full object-contain p-0.5"
							/>
							<span className="absolute inset-0 hidden items-center justify-center bg-slate-900/50 text-white group-hover:flex">
								<Eye className="h-4 w-4" />
							</span>
						</button>
						<div className="flex min-w-0 flex-col">
							<span className="truncate text-[11px] text-slate-500">
								{signature.signedAt.replace("T", " ").replace("Z", "")}
							</span>
							<div className="flex gap-1">
								<button
									className="btn-ghost !px-1 !py-0.5 text-xs"
									onClick={clearSignature}
								>
									<Eraser className="h-3.5 w-3.5" /> Wyczyść
								</button>
								<button
									className="btn-ghost !px-1 !py-0.5 text-xs"
									onClick={requestSignature}
									disabled={!tabletStatus.connected}
								>
									<PenLine className="h-3.5 w-3.5" /> Ponów
								</button>
							</div>
						</div>
					</>
				) : isPendingHere ? (
					<>
						<Loader2 className="h-4 w-4 shrink-0 animate-spin text-slate-500" />
						<span className="text-xs text-slate-500">Czekam na podpis…</span>
						<button
							className="btn-secondary !px-2 !py-1 text-xs"
							onClick={cancelRequest}
						>
							<X className="h-3.5 w-3.5" /> Anuluj
						</button>
					</>
				) : (
					<button
						className="btn-secondary !px-2 !py-1 text-xs"
						onClick={requestSignature}
						disabled={!tabletStatus.connected}
						title={
							tabletStatus.connected
								? undefined
								: "Połącz tablet w widoku „Połączenie z tabletem”."
						}
					>
						<PenLine className="h-3.5 w-3.5" /> Poproś o podpis
					</button>
				)}
				{preview && signature && (
					<Modal title="Podgląd podpisu" onClose={() => setPreview(false)}>
						<div className="flex flex-col items-center gap-2">
							<img
								src={signature.dataUrl}
								alt="Podpis"
								className="max-h-[60vh] w-full rounded border border-slate-200 bg-white object-contain signature-preview"
							/>
							<p className="text-sm text-slate-500">
								Podpisano: {signature.signedAt}
							</p>
						</div>
					</Modal>
				)}
			</div>
		);
	}

	if (column.colType === "boolean") {
		const checked = Boolean(record.values[column.id]);
		return (
			<label className="flex cursor-pointer items-center gap-2 py-1">
				<input
					type="checkbox"
					checked={checked}
					onChange={async (event) => {
						try {
							const updated = await api.updateRecord(record.id, {
								[column.id]: event.target.checked,
							});
							onRecordUpdated(updated);
						} catch (error) {
							toast(String(error), "error");
						}
					}}
				/>
				<span className="text-sm text-slate-600">
					{checked ? "tak" : "nie"}
				</span>
			</label>
		);
	}

	const isDate = column.colType === "date" || column.colType === "datetime";

	return (
		<div className="flex items-center gap-1">
			<input
				id={inputId}
				className="field"
				type={
					column.colType === "number"
						? "number"
						: column.colType === "date"
							? "date"
							: column.colType === "datetime"
								? "datetime-local"
								: "text"
				}
				value={draft}
				step={column.colType === "number" ? "any" : undefined}
				onChange={(event) => setDraft(event.target.value)}
				onBlur={() => void commit()}
				onKeyDown={onKeyDown}
				placeholder={column.colType === "text" ? "…" : undefined}
			/>
			{column.colType === "number" && (
				<div className="flex flex-col">
					<button
						className="rounded border border-slate-200 px-1 text-slate-500 hover:bg-slate-100"
						tabIndex={-1}
						onClick={() => {
							const next = String((Number(draft.replace(",", ".")) || 0) + 1);
							setDraft(next);
							void commit(next);
						}}
						aria-label="Zwiększ"
					>
						<Plus className="h-3 w-3" />
					</button>
					<button
						className="rounded border border-slate-200 px-1 text-slate-500 hover:bg-slate-100"
						tabIndex={-1}
						onClick={() => {
							const next = String((Number(draft.replace(",", ".")) || 0) - 1);
							setDraft(next);
							void commit(next);
						}}
						aria-label="Zmniejsz"
					>
						<Minus className="h-3 w-3" />
					</button>
				</div>
			)}
			{isDate && (
				<button
					className="btn-ghost !px-1.5 shrink-0"
					tabIndex={-1}
					title={
						column.colType === "date" ? "Wybierz datę" : "Wybierz datę i czas"
					}
					onClick={() => {
						const input = document.getElementById(inputId) as
							| (HTMLInputElement & { showPicker?: () => void })
							| null;
						if (input?.showPicker) {
							input.showPicker();
							return;
						}
						const now = new Date();
						const pad = (n: number) => String(n).padStart(2, "0");
						const next =
							column.colType === "date"
								? `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
								: `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}T${pad(now.getHours())}:${pad(now.getMinutes())}`;
						setDraft(next);
						void commit(next);
					}}
				>
					{column.colType === "date" ? (
						<CalendarDays className="h-4 w-4" />
					) : (
						<Clock className="h-4 w-4" />
					)}
				</button>
			)}
			{saving && <Check className="h-3.5 w-3.5 shrink-0 text-emerald-600" />}
		</div>
	);
}
