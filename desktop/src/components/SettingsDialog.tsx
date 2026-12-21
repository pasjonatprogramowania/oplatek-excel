import { Moon, Sun, Type } from "lucide-react";
import { MAX_SCALE, MIN_SCALE, SCALE_STEP } from "../theme";
import { Modal } from "./ui";

interface SettingsDialogProps {
	dark: boolean;
	onToggleTheme: () => void;
	scale: number;
	onScaleChange: (value: number) => void;
	onClose: () => void;
}

/** Ustawienia aplikacji: motyw i skala interfejsu (100-300%). */
export function SettingsDialog({
	dark,
	onToggleTheme,
	scale,
	onScaleChange,
	onClose,
}: SettingsDialogProps) {
	return (
		<Modal title="Ustawienia" onClose={onClose}>
			<div className="flex flex-col gap-6">
				<section>
					<p className="label">Motyw</p>
					<div className="flex gap-2">
						<button
							className={`flex flex-1 items-center justify-center gap-2 rounded-md border px-3 py-2 text-sm ${
								dark
									? "border-slate-300 text-slate-600 hover:bg-slate-50"
									: "border-slate-500 bg-slate-900 font-medium text-white"
							}`}
							onClick={() => {
								if (dark) onToggleTheme();
							}}
							aria-pressed={!dark}
						>
							<Sun className="h-4 w-4" /> Jasny
						</button>
						<button
							className={`flex flex-1 items-center justify-center gap-2 rounded-md border px-3 py-2 text-sm ${
								dark
									? "border-slate-500 bg-slate-900 font-medium text-white"
									: "border-slate-300 text-slate-600 hover:bg-slate-50"
							}`}
							onClick={() => {
								if (!dark) onToggleTheme();
							}}
							aria-pressed={dark}
						>
							<Moon className="h-4 w-4" /> Ciemny
						</button>
					</div>
				</section>

				<section>
					<p className="label">
						<Type className="mr-1 inline h-3.5 w-3.5" />
						Rozmiar czcionki interfejsu:{" "}
						<strong className="text-slate-900">{scale}%</strong>
					</p>
					<input
						type="range"
						min={MIN_SCALE}
						max={MAX_SCALE}
						step={SCALE_STEP}
						value={scale}
						onChange={(event) => onScaleChange(Number(event.target.value))}
						className="w-full accent-slate-700"
						aria-label="Skala interfejsu w procentach"
					/>
					<div className="mt-1 flex justify-between text-xs text-slate-400">
						<span>{MIN_SCALE}%</span>
						<span>200%</span>
						<span>{MAX_SCALE}%</span>
					</div>
					<div className="mt-3 flex items-center gap-2">
						<button
							className="btn-secondary"
							onClick={() =>
								onScaleChange(Math.max(MIN_SCALE, scale - SCALE_STEP))
							}
							disabled={scale <= MIN_SCALE}
						>
							−10%
						</button>
						<button
							className="btn-secondary"
							onClick={() =>
								onScaleChange(Math.min(MAX_SCALE, scale + SCALE_STEP))
							}
							disabled={scale >= MAX_SCALE}
						>
							+10%
						</button>
						<button
							className="btn-ghost ml-auto"
							onClick={() => onScaleChange(100)}
							disabled={scale === 100}
						>
							Domyślna (100%)
						</button>
					</div>
				</section>
			</div>
		</Modal>
	);
}
