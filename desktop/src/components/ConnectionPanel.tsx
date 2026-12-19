import { useEffect, useState } from "react";
import DOMPurify from "dompurify";
import {
	Check,
	Copy,
	Eye,
	EyeOff,
	Link2,
	Loader2,
	Network,
	RefreshCw,
	ShieldAlert,
	Smartphone,
	Wifi,
	X,
} from "lucide-react";
import { api } from "../api";
import type { ConnectionInfo, TabletStatus } from "../types";
import type { ToastKind } from "./ui";

interface ConnectionPanelProps {
	tabletStatus: TabletStatus;
	toast: (message: string, kind?: ToastKind) => void;
}

/** Widok „Połączenie z tabletem”: QR, adres, token, interfejs sieciowy i status. */
export function ConnectionPanel({ tabletStatus, toast }: ConnectionPanelProps) {
	const [info, setInfo] = useState<ConnectionInfo | null>(null);
	const [error, setError] = useState<string | null>(null);
	const [showToken, setShowToken] = useState(false);
	const [copied, setCopied] = useState<string | null>(null);

	async function load() {
		try {
			setInfo(await api.getConnectionInfo());
			setError(null);
		} catch (err) {
			setError(String(err));
		}
	}

	useEffect(() => {
		void load();
	}, []);

	async function selectInterface(ip: string) {
		try {
			setInfo(await api.selectInterface(ip));
		} catch (err) {
			toast(String(err), "error");
		}
	}

	async function copy(value: string, label: string) {
		try {
			await navigator.clipboard.writeText(value);
			setCopied(label);
			window.setTimeout(() => setCopied(null), 1500);
		} catch {
			toast("Nie udało się skopiować do schowka.", "error");
		}
	}

	async function cancelPending() {
		try {
			await api.cancelSignatureRequest();
		} catch (err) {
			toast(String(err), "error");
		}
	}

	if (error) {
		return (
			<div className="m-4 rounded-lg border border-red-300 bg-red-50 p-4 text-sm text-red-800">
				<p>Nie udało się odczytać informacji o połączeniu: {error}</p>
				<button
					className="btn-secondary mt-3"
					onClick={() => {
						setError(null);
						void load();
					}}
				>
					Spróbuj ponownie
				</button>
			</div>
		);
	}

	if (!info) {
		return (
			<div className="flex h-full items-center justify-center text-slate-500">
				<Loader2 className="mr-2 h-4 w-4 animate-spin" /> Ładowanie…
			</div>
		);
	}

	const sanitizedQr = DOMPurify.sanitize(info.qrSvg, {
		USE_PROFILES: { svg: true, svgFilters: true },
	});

	return (
		<div className="grid h-full grid-cols-[minmax(0,1fr)_360px] gap-4 overflow-auto p-4">
			<div className="flex flex-col gap-4">
				<section className="rounded-lg border border-slate-200 bg-white p-5">
					<div className="flex items-start justify-between gap-3">
						<div>
							<h2 className="text-lg font-semibold text-slate-900">
								Połącz tablet
							</h2>
							<p className="mt-1 text-sm text-slate-500">
								Otwórz aplikację na tablecie i zeskanuj kod QR (albo wpisz adres
								i token ręcznie). Oba urządzenia muszą być w tej samej sieci
								Wi-Fi.
							</p>
						</div>
						<button
							className="btn-secondary shrink-0"
							onClick={() => void load()}
						>
							<RefreshCw className="h-4 w-4" /> Odśwież
						</button>
					</div>

					<div className="mt-5 flex flex-wrap items-start gap-6">
						<div
							className="rounded-xl border border-slate-200 bg-white p-3 qr-surface [&_svg]:h-56 [&_svg]:w-56"
							dangerouslySetInnerHTML={{ __html: sanitizedQr }}
						/>
						<div className="flex min-w-64 flex-1 flex-col gap-3">
							<div>
								<span className="label">Adres serwera</span>
								<div className="flex items-center gap-2">
									<code className="flex-1 truncate rounded-md bg-slate-100 px-2 py-1.5 font-mono text-sm text-slate-800">
										{info.wsUrl}
									</code>
									<button
										className="btn-ghost !p-1.5"
										onClick={() => void copy(info.wsUrl, "url")}
										title="Kopiuj adres"
									>
										{copied === "url" ? (
											<Check className="h-4 w-4 text-emerald-600" />
										) : (
											<Copy className="h-4 w-4" />
										)}
									</button>
								</div>
							</div>
							<div>
								<span className="label">Token parowania</span>
								<div className="flex items-center gap-2">
									<code className="flex-1 truncate rounded-md bg-slate-100 px-2 py-1.5 font-mono text-sm text-slate-800">
										{showToken ? info.token : "•".repeat(32)}
									</code>
									<button
										className="btn-ghost !p-1.5"
										onClick={() => setShowToken((value) => !value)}
										title={showToken ? "Ukryj token" : "Pokaż token"}
									>
										{showToken ? (
											<EyeOff className="h-4 w-4" />
										) : (
											<Eye className="h-4 w-4" />
										)}
									</button>
									<button
										className="btn-ghost !p-1.5"
										onClick={() => void copy(info.token, "token")}
										title="Kopiuj token"
									>
										{copied === "token" ? (
											<Check className="h-4 w-4 text-emerald-600" />
										) : (
											<Copy className="h-4 w-4" />
										)}
									</button>
								</div>
							</div>
							<div>
								<span className="label">Interfejs sieciowy</span>
								<select
									className="field"
									value={info.selectedIp}
									onChange={(event) => void selectInterface(event.target.value)}
								>
									{info.interfaces.map((iface) => (
										<option key={iface.ip} value={iface.ip}>
											{iface.name} — {iface.ip}
											{iface.recommended ? " (zalecany)" : ""}
										</option>
									))}
								</select>
							</div>
							<div className="flex gap-2">
								<button
									className="btn-secondary"
									onClick={() => void copy(info.pairingJson, "pairing")}
								>
									{copied === "pairing" ? (
										<Check className="h-4 w-4 text-emerald-600" />
									) : (
										<Copy className="h-4 w-4" />
									)}{" "}
									Kopiuj dane parowania
								</button>
							</div>
							{info.warning && (
								<div className="flex items-start gap-2 rounded-md border border-amber-300 bg-amber-50 px-3 py-2 text-sm text-amber-900">
									<ShieldAlert className="mt-0.5 h-4 w-4 shrink-0" />
									<span>{info.warning}</span>
								</div>
							)}
							{!info.serverRunning && (
								<div className="flex items-start gap-2 rounded-md border border-red-300 bg-red-50 px-3 py-2 text-sm text-red-800">
									<X className="mt-0.5 h-4 w-4 shrink-0" />
									<span>
										Serwer LAN nie jest uruchomiony. Zrestartuj aplikację.
									</span>
								</div>
							)}
						</div>
					</div>
				</section>

				<section className="rounded-lg border border-slate-200 bg-white p-5">
					<h2 className="flex items-center gap-2 text-lg font-semibold text-slate-900">
						<Wifi className="h-5 w-5 text-slate-500" /> Jak to działa
					</h2>
					<ol className="mt-3 list-decimal space-y-2 pl-5 text-sm leading-relaxed text-slate-600">
						<li>
							Uruchom aplikację tabletową i zeskanuj kod QR z tego ekranu
							(przycisk „Skanuj kod QR”).
						</li>
						<li>
							Tablet łączy się bezpośrednio z tym komputerem przez Wi-Fi — bez
							chmury i bez internetu.
						</li>
						<li>
							W tabeli kliknij „Poproś o podpis”, a tablet otworzy pad podpisu
							dla wybranego wiersza.
						</li>
						<li>
							Podpis wraca na komputer i jest zapisywany przy wierszu (można go
							wyczyścić ręcznie).
						</li>
					</ol>
					<div className="mt-3 rounded-md bg-slate-50 px-3 py-2 text-xs leading-relaxed text-slate-500">
						Zapora sieciowa: przy pierwszym uruchomieniu system może zapytać o
						dostęp do sieci — zezwól aplikacji na połączenia w sieciach
						prywatnych. Port serwera: <strong>{info.port}</strong>.
					</div>
				</section>
			</div>

			<aside className="flex flex-col gap-4">
				<section className="rounded-lg border border-slate-200 bg-white p-5">
					<h2 className="flex items-center gap-2 text-base font-semibold text-slate-900">
						<Smartphone className="h-4 w-4 text-slate-500" /> Status tabletu
					</h2>
					<div className="mt-3 flex items-center gap-2">
						<span
							className={`h-2.5 w-2.5 rounded-full ${tabletStatus.connected ? "bg-emerald-500" : "bg-slate-300"}`}
						/>
						<span className="text-sm font-medium text-slate-800">
							{tabletStatus.connected
								? `Połączono: ${tabletStatus.deviceName ?? "tablet"}`
								: "Rozłączono"}
						</span>
					</div>
					<dl className="mt-3 space-y-1.5 text-sm text-slate-600">
						<div className="flex justify-between gap-2">
							<dt className="text-slate-500">Platforma</dt>
							<dd>{tabletStatus.platform ?? "—"}</dd>
						</div>
						<div className="flex justify-between gap-2">
							<dt className="text-slate-500">Połączono od</dt>
							<dd>
								{tabletStatus.connectedAt?.replace("T", " ").replace("Z", "") ??
									"—"}
							</dd>
						</div>
						<div className="flex justify-between gap-2">
							<dt className="text-slate-500">Ostatni heartbeat</dt>
							<dd>
								{tabletStatus.lastHeartbeatAt
									?.replace("T", " ")
									.replace("Z", "") ?? "—"}
							</dd>
						</div>
					</dl>
				</section>

				<section className="rounded-lg border border-slate-200 bg-white p-5">
					<h2 className="flex items-center gap-2 text-base font-semibold text-slate-900">
						<Link2 className="h-4 w-4 text-slate-500" /> Oczekujące żądanie
					</h2>
					{tabletStatus.pendingRequest ? (
						<div className="mt-3 rounded-md border border-amber-200 bg-amber-50 p-3">
							<p className="text-sm font-medium text-amber-900">
								{tabletStatus.pendingRequest.title}
							</p>
							{tabletStatus.pendingRequest.subtitle && (
								<p className="mt-0.5 text-xs text-amber-800">
									{tabletStatus.pendingRequest.subtitle}
								</p>
							)}
							<div className="mt-2 flex items-center justify-between gap-2">
								<span className="flex items-center gap-1 text-xs text-amber-800">
									<Loader2 className="h-3 w-3 animate-spin" /> Czekam na podpis…
								</span>
								<button
									className="btn-secondary !px-2 !py-1 text-xs"
									onClick={cancelPending}
								>
									Anuluj
								</button>
							</div>
						</div>
					) : (
						<p className="mt-2 text-sm text-slate-500">
							Brak oczekującego żądania podpisu.
						</p>
					)}
				</section>

				<section className="rounded-lg border border-slate-200 bg-white p-5">
					<h2 className="flex items-center gap-2 text-base font-semibold text-slate-900">
						<Network className="h-4 w-4 text-slate-500" /> Sieć
					</h2>
					<p className="mt-1 text-sm text-slate-500">
						Nazwa komputera:{" "}
						<strong className="text-slate-700">{info.hostName}</strong>
					</p>
					<ul className="mt-2 space-y-1 text-sm text-slate-600">
						{info.interfaces.map((iface) => (
							<li
								key={iface.ip}
								className="flex items-center justify-between gap-2"
							>
								<span className="truncate">{iface.name}</span>
								<code className="font-mono text-xs">{iface.ip}</code>
							</li>
						))}
					</ul>
				</section>
			</aside>
		</div>
	);
}
