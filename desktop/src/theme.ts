import { useCallback, useEffect, useState } from "react";

const THEME_KEY = "oplatek-theme";
const SCALE_KEY = "oplatek-ui-scale";

export const MIN_SCALE = 100;
export const MAX_SCALE = 300;
export const SCALE_STEP = 10;

/** Motyw jasny/ciemny z zapamiętaniem wyboru (klasa `dark` na <html>). */
export function useTheme() {
	const [dark, setDark] = useState<boolean>(() => {
		try {
			return localStorage.getItem(THEME_KEY) === "dark";
		} catch {
			return false;
		}
	});

	useEffect(() => {
		document.documentElement.classList.toggle("dark", dark);
		try {
			localStorage.setItem(THEME_KEY, dark ? "dark" : "light");
		} catch {
			// brak dostępu do localStorage (np. tryb prywatny webview)
		}
	}, [dark]);

	const toggle = useCallback(() => setDark((value) => !value), []);
	return { dark, toggle };
}

/** Skala interfejsu 100-300% (zoom webview, z fallbackiem na CSS zoom). */
export async function applyUiScale(percent: number): Promise<void> {
	const scale = percent / 100;
	try {
		const { getCurrentWebview } = await import("@tauri-apps/api/webview");
		await getCurrentWebview().setZoom(scale);
	} catch {
		document.documentElement.style.zoom = String(scale);
	}
}

export function useUiScale() {
	const [scale, setScale] = useState<number>(() => {
		try {
			const raw = Number(localStorage.getItem(SCALE_KEY));
			if (Number.isFinite(raw) && raw >= MIN_SCALE && raw <= MAX_SCALE) {
				return Math.round(raw / SCALE_STEP) * SCALE_STEP;
			}
		} catch {
			// ignorujemy
		}
		return 100;
	});

	useEffect(() => {
		void applyUiScale(scale);
		try {
			localStorage.setItem(SCALE_KEY, String(scale));
		} catch {
			// ignorujemy
		}
	}, [scale]);

	return { scale, setScale };
}

/** Ustawia zapamiętany motyw przed pierwszym renderem (bez mignięcia jasnego tła). */
export function applyStoredTheme(): void {
	try {
		if (localStorage.getItem(THEME_KEY) === "dark") {
			document.documentElement.classList.add("dark");
		}
	} catch {
		// ignorujemy
	}
}
