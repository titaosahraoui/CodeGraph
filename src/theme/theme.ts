// The light/dark theme, remembered between sessions.

export type Theme = "dark" | "light";

/** The part of `Storage` (localStorage) the theme needs. */
export type ThemeStorage = Pick<Storage, "getItem" | "setItem">;

const THEME_KEY = "codegraph.theme";

const NO_STORAGE: ThemeStorage = { getItem: () => null, setItem: () => {} };

/** `localStorage`, or a storage that keeps nothing where the webview refuses it. */
export function browserStorage(): ThemeStorage {
  try {
    return window.localStorage;
  } catch {
    return NO_STORAGE;
  }
}

/** The theme the user picked last, else the system's (`prefersLight`). */
export function loadTheme(storage: ThemeStorage, prefersLight: boolean): Theme {
  let stored: string | null = null;
  try {
    stored = storage.getItem(THEME_KEY);
  } catch {
    // Storage disabled: fall back to the system theme.
  }
  if (stored === "dark" || stored === "light") return stored;
  return prefersLight ? "light" : "dark";
}

/** Remembers `theme`; a storage that refuses only loses the memory. */
export function saveTheme(storage: ThemeStorage, theme: Theme): void {
  try {
    storage.setItem(THEME_KEY, theme);
  } catch {
    // Nothing else depends on it.
  }
}
