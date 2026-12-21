import { useCallback, useEffect, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
	FileText,
	Loader2,
	Pencil,
	Plus,
	Settings,
	Smartphone,
	Table2,
	Trash2,
} from "lucide-react";
import { api } from "./api";
import { ConnectionPanel } from "./components/ConnectionPanel";
import { DataTable } from "./components/DataTable";
import { TemplateEditor } from "./components/TemplateEditor";
import { ConfirmDialog, Modal, ToastStack, useToasts } from "./components/ui";
import type {
	Column,
	RecordRow,
	SignatureSavedEvent,
	Table,
	TabletStatus,
	Template,
} from "./types";
import { useTheme, useUiScale } from "./theme";
import { SettingsDialog } from "./components/SettingsDialog";

type View = "table" | "template" | "connection";

const EMPTY_STATUS: TabletStatus = {
	connected: false,
	deviceName: null,
	platform: null,
	connectedAt: null,
	lastHeartbeatAt: null,
	pendingRequest: null,
};

const NAV_ITEMS: { id: View; label: string; icon: typeof Table2 }[] = [
	{ id: "table", label: "Tabela", icon: Table2 },
	{ id: "template", label: "Kreator dokumentu", icon: FileText },
	{ id: "connection", label: "Połączenie z tabletem", icon: Smartphone },
];

export default function App() {
	const { toasts, toast, dismiss } = useToasts();
	const { dark, toggle: toggleTheme } = useTheme();
	const { scale, setScale } = useUiScale();
	const [showSettings, setShowSettings] = useState(false);
	const [view, setView] = useState<View>("table");
	const [columns, setColumns] = useState<Column[]>([]);
	const [records, setRecords] = useState<RecordRow[]>([]);
	const [templates, setTemplates] = useState<Template[]>([]);
	const [tables, setTables] = useState<Table[]>([]);
	const [activeTableId, setActiveTableId] = useState<string | null>(null);
	const [tableDialog, setTableDialog] = useState<{
		mode: "create" | "rename";
		name: string;
	} | null>(null);
	const [tableToDelete, setTableToDelete] = useState<Table | null>(null);
	const [tabletStatus, setTabletStatus] = useState<TabletStatus>(EMPTY_STATUS);
	const [loading, setLoading] = useState(true);

	const loadColumns = useCallback(
		async () => setColumns(await api.getColumns()),
		[],
	);
	const loadRecords = useCallback(
		async () => setRecords(await api.listRecords()),
		[],
	);
	const loadTemplates = useCallback(
		async () => setTemplates(await api.listTemplates()),
		[],
	);
	const loadTables = useCallback(async () => {
		const [items, activeId] = await Promise.all([
			api.listTables(),
			api.getActiveTableId(),
		]);
		setTables(items);
		setActiveTableId(activeId);
	}, []);
	const reload = useCallback(async () => {
		await Promise.all([
			loadTables(),
			loadColumns(),
			loadRecords(),
			loadTemplates(),
		]);
	}, [loadTables, loadColumns, loadRecords, loadTemplates]);

	useEffect(() => {
		reload()
			.catch((error) =>
				toast(`Nie udało się wczytać danych: ${error}`, "error"),
			)
			.finally(() => setLoading(false));
	}, [reload, toast]);

	useEffect(() => {
		let disposed = false;
		const unlisteners: UnlistenFn[] = [];
		void (async () => {
			const un1 = await listen<TabletStatus>("tablet-status", (event) =>
				setTabletStatus(event.payload),
			);
			const un2 = await listen<SignatureSavedEvent>("signature-saved", () => {
				void loadRecords();
			});
			if (disposed) {
				un1();
				un2();
			} else {
				unlisteners.push(un1, un2);
			}
		})();
		api
			.getTabletStatus()
			.then(setTabletStatus)
			.catch(() => {});
		return () => {
			disposed = true;
			unlisteners.forEach((unlisten) => unlisten());
		};
	}, [loadRecords]);

	const switchTable = useCallback(
		async (id: string) => {
			if (id === activeTableId) return;
			try {
				await api.setActiveTable(id);
				setActiveTableId(id);
				await Promise.all([loadColumns(), loadRecords()]);
			} catch (error) {
				toast(`Nie udało się przełączyć tabeli: ${error}`, "error");
			}
		},
		[activeTableId, loadColumns, loadRecords, toast],
	);

	const saveTableDialog = useCallback(async () => {
		if (!tableDialog || !tableDialog.name.trim()) return;
		const name = tableDialog.name.trim();
		try {
			if (tableDialog.mode === "create") {
				const created = await api.createTable(name);
				await api.setActiveTable(created.id);
				setTableDialog(null);
				await Promise.all([loadTables(), loadColumns(), loadRecords()]);
			} else if (activeTableId) {
				await api.renameTable(activeTableId, name);
				setTableDialog(null);
				await loadTables();
			}
		} catch (error) {
			toast(`Nie udało się zapisać tabeli: ${error}`, "error");
		}
	}, [activeTableId, loadColumns, loadRecords, loadTables, tableDialog, toast]);

	const removeTable = useCallback(async () => {
		if (!tableToDelete) return;
		try {
			await api.deleteTable(tableToDelete.id);
			setTableToDelete(null);
			await Promise.all([loadTables(), loadColumns(), loadRecords()]);
		} catch (error) {
			toast(`Nie udało się usunąć tabeli: ${error}`, "error");
		}
	}, [loadColumns, loadRecords, loadTables, tableToDelete, toast]);

	const onRecordUpdated = useCallback((record: RecordRow) => {
		setRecords((items) =>
			items.map((item) => (item.id === record.id ? record : item)),
		);
	}, []);

	return (
		<div className="flex h-full">
			<aside className="flex w-60 shrink-0 flex-col border-r border-slate-200 bg-white">
				<div className="flex items-center gap-2.5 px-4 py-4">
					<img
						src="/icon.svg"
						alt=""
						aria-hidden="true"
						className="h-9 w-9 shrink-0 rounded-lg"
					/>
					<div>
						<p className="text-sm font-semibold leading-tight text-slate-900">
							Katalog opłatka
						</p>
						<p className="text-xs text-slate-500">ewidencja wydań</p>
					</div>
				</div>
				<div className="mx-2 mt-1 rounded-lg border border-slate-200 p-2">
					<div className="flex items-center justify-between">
						<span className="text-xs font-medium uppercase tracking-wide text-slate-500">
							Tabela
						</span>
						<div className="flex gap-0.5">
							<button
								className="btn-ghost px-1.5 py-1"
								title="Zmień nazwę tabeli"
								disabled={!activeTableId}
								onClick={() =>
									setTableDialog({
										mode: "rename",
										name:
											tables.find((table) => table.id === activeTableId)
												?.name ?? "",
									})
								}
							>
								<Pencil className="h-3.5 w-3.5" />
							</button>
							<button
								className="btn-ghost px-1.5 py-1"
								title="Usuń tabelę"
								disabled={!activeTableId || tables.length <= 1}
								onClick={() =>
									setTableToDelete(
										tables.find((table) => table.id === activeTableId) ?? null,
									)
								}
							>
								<Trash2 className="h-3.5 w-3.5" />
							</button>
						</div>
					</div>
					<select
						className="field"
						value={activeTableId ?? ""}
						disabled={tables.length === 0}
						onChange={(event) => void switchTable(event.target.value)}
					>
						{tables.map((table) => (
							<option key={table.id} value={table.id}>
								{table.name}
							</option>
						))}
					</select>
					<button
						className="btn-secondary mt-1 w-full"
						onClick={() => setTableDialog({ mode: "create", name: "" })}
					>
						<Plus className="h-3.5 w-3.5" /> Nowa tabela
					</button>
				</div>
				<nav className="mt-2 flex flex-col gap-0.5 px-2">
					{NAV_ITEMS.map((item) => {
						const Icon = item.icon;
						const active = view === item.id;
						return (
							<button
								key={item.id}
								onClick={() => setView(item.id)}
								className={`flex items-center gap-2 rounded-md px-3 py-2 text-left text-sm transition-colors ${
									active
										? "bg-slate-900 font-medium text-white"
										: "text-slate-600 hover:bg-slate-100 hover:text-slate-900"
								}`}
							>
								<Icon className="h-4 w-4" />
								{item.label}
							</button>
						);
					})}
				</nav>
				<div className="mt-auto border-t border-slate-200 p-3 text-xs text-slate-500">
					<div className="flex items-center gap-2">
						<span
							className={`h-2 w-2 rounded-full ${tabletStatus.connected ? "bg-emerald-500" : "bg-slate-300"}`}
						/>
						<span className="truncate">
							{tabletStatus.connected
								? `Tablet: ${tabletStatus.deviceName ?? "połączony"}`
								: "Tablet: rozłączony"}
						</span>
					</div>
					{tabletStatus.pendingRequest && (
						<button
							className="mt-1 flex w-full items-center gap-1 rounded bg-amber-50 px-2 py-1 text-amber-800 hover:bg-amber-100"
							onClick={() => setView("table")}
						>
							<Loader2 className="h-3 w-3 animate-spin" /> Oczekuje podpis…
						</button>
					)}
					<button
						className="mt-2 flex w-full items-center justify-between rounded px-2 py-1 hover:bg-slate-100"
						onClick={() => setShowSettings(true)}
					>
						<span>Ustawienia</span>
						<Settings className="h-3.5 w-3.5" />
					</button>
				</div>
			</aside>

			<main className="min-w-0 flex-1">
				{loading ? (
					<div className="flex h-full items-center justify-center text-slate-500">
						<Loader2 className="mr-2 h-5 w-5 animate-spin" /> Wczytywanie
						danych…
					</div>
				) : view === "table" ? (
					<DataTable
						key={activeTableId ?? "table"}
						columns={columns}
						records={records}
						templates={templates}
						tabletStatus={tabletStatus}
						toast={toast}
						onRecordUpdated={onRecordUpdated}
						onReload={async () => {
							await Promise.all([loadColumns(), loadRecords()]);
						}}
						onColumnsChanged={async () => {
							await Promise.all([loadColumns(), loadRecords()]);
						}}
					/>
				) : view === "template" ? (
					<TemplateEditor
						templates={templates}
						columns={columns}
						records={records}
						toast={toast}
						onTemplatesChanged={loadTemplates}
					/>
				) : (
					<ConnectionPanel tabletStatus={tabletStatus} toast={toast} />
				)}
			</main>

			{tableDialog && (
				<Modal
					title={
						tableDialog.mode === "create" ? "Nowa tabela" : "Zmień nazwę tabeli"
					}
					onClose={() => setTableDialog(null)}
				>
					<form
						onSubmit={(event) => {
							event.preventDefault();
							void saveTableDialog();
						}}
					>
						<label className="label" htmlFor="table-name">
							Nazwa tabeli
						</label>
						<input
							id="table-name"
							className="field"
							value={tableDialog.name}
							maxLength={80}
							autoFocus
							onChange={(event) =>
								setTableDialog((dialog) =>
									dialog ? { ...dialog, name: event.target.value } : dialog,
								)
							}
						/>
						<div className="mt-4 flex justify-end gap-2">
							<button
								type="button"
								className="btn-secondary"
								onClick={() => setTableDialog(null)}
							>
								Anuluj
							</button>
							<button
								type="submit"
								className="btn-primary"
								disabled={!tableDialog.name.trim()}
							>
								Zapisz
							</button>
						</div>
					</form>
				</Modal>
			)}
			{tableToDelete && (
				<ConfirmDialog
					title="Usuń tabelę"
					message={`Usunąć tabelę „${tableToDelete.name}” wraz ze wszystkimi wierszami, kolumnami i podpisami?`}
					confirmLabel="Usuń tabelę"
					danger
					onCancel={() => setTableToDelete(null)}
					onConfirm={() => void removeTable()}
				/>
			)}

			{showSettings && (
				<SettingsDialog
					dark={dark}
					onToggleTheme={toggleTheme}
					scale={scale}
					onScaleChange={setScale}
					onClose={() => setShowSettings(false)}
				/>
			)}

			<ToastStack toasts={toasts} onDismiss={dismiss} />
		</div>
	);
}
