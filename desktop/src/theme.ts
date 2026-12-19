import { useCallback, useEffect, useState } from "react";

const STORAGE_KEY = "oplatek-theme";

/** Motyw jasny/ciemny z zapamiętaniem wyboru (klasa `dark` na <html>). */
export function useTheme() {
	const [dark, setDark] = useState<boolean>(() => {
		try {
			return localStorage.getItem(STORAGE_KEY) === "dark";
		} catch {
			return false;
		}
	});

	useEffect(() => {
		document.documentElement.classList.toggle("dark", dark);
		try {
			localStorage.setItem(STORAGE_KEY, dark ? "dark" : "light");
		} catch {
			// brak dostępu do localStorage (np. tryb prywatny webview)
		}
	}, [dark]);

	const toggle = useCallback(() => setDark((value) => !value), []);
	return { dark, toggle };
}

/** Ustawia zapamiętany motyw przed pierwszym renderem (bez mignięcia jasnego tła). */
export function applyStoredTheme(): void {
	try {
		if (localStorage.getItem(STORAGE_KEY) === "dark") {
			document.documentElement.classList.add("dark");
		}
	} catch {
		// ignorujemy
	}
}
