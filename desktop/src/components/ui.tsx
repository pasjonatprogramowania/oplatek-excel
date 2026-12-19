import { useCallback, useState } from "react";
import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";

export type ToastKind = "info" | "success" | "error";
export interface ToastItem {
	id: number;
	message: string;
	kind: ToastKind;
}

/** Prosty system powiadomień (toast) z automatycznym znikaniem. */
export function useToasts() {
	const [toasts, setToasts] = useState<ToastItem[]>([]);
	const toast = useCallback((message: string, kind: ToastKind = "info") => {
		const id = Date.now() + Math.random();
		setToasts((items) => [...items, { id, message, kind }]);
		window.setTimeout(() => {
			setToasts((items) => items.filter((item) => item.id !== id));
		}, 5000);
	}, []);
	const dismiss = useCallback((id: number) => {
		setToasts((items) => items.filter((item) => item.id !== id));
	}, []);
	return { toasts, toast, dismiss };
}

export function ToastStack({
	toasts,
	onDismiss,
}: {
	toasts: ToastItem[];
	onDismiss: (id: number) => void;
}) {
	return (
		<div className="pointer-events-none fixed bottom-4 right-4 z-50 flex w-96 flex-col gap-2">
			{toasts.map((item) => {
				const Icon =
					item.kind === "error"
						? AlertCircle
						: item.kind === "success"
							? CheckCircle2
							: Info;
				const accent =
					item.kind === "error"
						? "border-red-300 bg-red-50 text-red-900"
						: item.kind === "success"
							? "border-emerald-300 bg-emerald-50 text-emerald-900"
							: "border-slate-300 bg-white text-slate-900";
				return (
					<div
						key={item.id}
						className={`pointer-events-auto flex items-start gap-2 rounded-lg border px-3 py-2 text-sm shadow-lg ${accent}`}
					>
						<Icon className="mt-0.5 h-4 w-4 shrink-0" />
						<span className="flex-1 whitespace-pre-wrap">{item.message}</span>
						<button
							className="rounded p-0.5 hover:bg-black/5"
							onClick={() => onDismiss(item.id)}
							aria-label="Zamknij"
						>
							<X className="h-4 w-4" />
						</button>
					</div>
				);
			})}
		</div>
	);
}

/** Modal potwierdzenia akcji destrukcyjnej. */
export function ConfirmDialog({
	title,
	message,
	confirmLabel = "Potwierdź",
	danger = false,
	onConfirm,
	onCancel,
}: {
	title: string;
	message: string;
	confirmLabel?: string;
	danger?: boolean;
	onConfirm: () => void;
	onCancel: () => void;
}) {
	return (
		<div
			className="fixed inset-0 z-40 flex items-center justify-center bg-slate-900/40 p-6"
			onMouseDown={onCancel}
		>
			<div
				className="w-full max-w-md rounded-xl border border-slate-200 bg-white p-5 shadow-2xl"
				onMouseDown={(event) => event.stopPropagation()}
			>
				<h3 className="text-base font-semibold text-slate-900">{title}</h3>
				<p className="mt-2 text-sm leading-relaxed text-slate-600">{message}</p>
				<div className="mt-5 flex justify-end gap-2">
					<button className="btn-secondary" onClick={onCancel}>
						Anuluj
					</button>
					<button
						className={danger ? "btn-danger" : "btn-primary"}
						onClick={onConfirm}
						autoFocus
					>
						{confirmLabel}
					</button>
				</div>
			</div>
		</div>
	);
}

/** Modal z dowolną zawartością. */
export function Modal({
	title,
	children,
	onClose,
	wide = false,
}: {
	title: string;
	children: React.ReactNode;
	onClose: () => void;
	wide?: boolean;
}) {
	return (
		<div
			className="fixed inset-0 z-40 flex items-center justify-center bg-slate-900/40 p-6"
			onMouseDown={onClose}
		>
			<div
				className={`flex max-h-[90vh] w-full ${wide ? "max-w-4xl" : "max-w-xl"} flex-col rounded-xl border border-slate-200 bg-white shadow-2xl`}
				onMouseDown={(event) => event.stopPropagation()}
			>
				<div className="flex items-center justify-between border-b border-slate-200 px-5 py-3">
					<h3 className="text-base font-semibold text-slate-900">{title}</h3>
					<button
						className="rounded p-1 text-slate-500 hover:bg-slate-100"
						onClick={onClose}
						aria-label="Zamknij"
					>
						<X className="h-4 w-4" />
					</button>
				</div>
				<div className="overflow-y-auto p-5">{children}</div>
			</div>
		</div>
	);
}
