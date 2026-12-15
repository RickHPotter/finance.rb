export type ThemeMode = "light" | "dark" | "system";

const THEME_STORAGE_KEY = "finance.theme";

export function normalizeThemeMode(raw?: string | null): ThemeMode {
  if (raw === "dark" || raw === "light" || raw === "system") {
    return raw;
  }
  return "system";
}

export function readStoredThemeMode(): ThemeMode | null {
  try {
    const raw = window.localStorage.getItem(THEME_STORAGE_KEY);
    return raw ? normalizeThemeMode(raw) : null;
  } catch {
    return null;
  }
}

export function writeStoredThemeMode(mode: ThemeMode): void {
  try {
    window.localStorage.setItem(THEME_STORAGE_KEY, mode);
  } catch {
    // Ignore storage unavailability
  }
}

export function resolveDarkMode(mode: ThemeMode): boolean {
  if (mode === "dark") {
    return true;
  }
  if (mode === "light") {
    return false;
  }
  try {
    return window.matchMedia?.("(prefers-color-scheme: dark)")?.matches ?? false;
  } catch {
    return false;
  }
}

export function applyThemeToDocument(mode: ThemeMode): boolean {
  const isDark = resolveDarkMode(mode);
  if (typeof document !== "undefined") {
    document.documentElement.classList.toggle("dark", isDark);
  }
  return isDark;
}
