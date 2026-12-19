import { useCallback, useEffect, useState } from "react";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { FileText, Loader2, Moon, Smartphone, Sun, Table2 } from "lucide-react";
import { api } from "./api";
import { ConnectionPanel } from "./components/ConnectionPanel";
import { DataTable } from "./components/DataTable";
import { TemplateEditor } from "./components/TemplateEditor";
import { ToastStack, useToasts } from "./components/ui";
import type {
	Column,
	RecordRow,
	SignatureSavedEvent,
	TabletStatus,
	Template,
} from "./types";
import { useTheme } from "./theme";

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
	const [view, setView] = useState<View>("table");
	const [columns, setColumns] = useState<Column[]>([]);
	const [records, setRecords] = useState<RecordRow[]>([]);
	const [templates, setTemplates] = useState<Template[]>([]);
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
	const reload = useCallback(async () => {
		await Promise.all([loadColumns(), loadRecords(), loadTemplates()]);
	}, [loadColumns, loadRecords, loadTemplates]);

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

	const onRecordUpdated = useCallback((record: RecordRow) => {
		setRecords((items) =>
			items.map((item) => (item.id === record.id ? record : item)),
		);
	}, []);

	return (
		<div className="flex h-full">
			<aside className="flex w-60 shrink-0 flex-col border-r border-slate-200 bg-white">
				<div className="flex items-center gap-2 px-4 py-4">
					<span className="flex h-9 w-9 items-center justify-center rounded-lg bg-slate-900 text-lg font-bold text-white">
						O
					</span>
					<div>
						<p className="text-sm font-semibold leading-tight text-slate-900">
							Katalog opłatka
						</p>
						<p className="text-xs text-slate-500">wydani księgowe</p>
					</div>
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
						onClick={toggleTheme}
						title="Przełącz motyw jasny/ciemny"
					>
						<span>{dark ? "Motyw ciemny" : "Motyw jasny"}</span>
						{dark ? (
							<Sun className="h-3.5 w-3.5" />
						) : (
							<Moon className="h-3.5 w-3.5" />
						)}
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

			<ToastStack toasts={toasts} onDismiss={dismiss} />
		</div>
	);
}
