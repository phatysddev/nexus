import type { PreferencesConfig } from "../types";

export const DEFAULT_PREFERENCES: PreferencesConfig = {
  theme: "dark",
  density: "comfortable",
  scale: 1.0,
  reduceMotion: false,
  chatEnterToSend: true,
  chatExpandSummaryByDefault: false,
  defaultTemporaryChat: false,
  quickBarShortcut: "CommandOrControl+Shift+Space",
};

export function resolveTheme(theme: PreferencesConfig["theme"]): "dark" | "light" {
  if (theme === "system") {
    if (typeof window !== "undefined" && window.matchMedia) {
      return window.matchMedia("(prefers-color-scheme: dark)").matches
        ? "dark"
        : "light";
    }
    return "dark";
  }
  return theme;
}

export function applyPreferencesToDocument(prefs: PreferencesConfig) {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  root.dataset.theme = resolveTheme(prefs.theme);
  root.dataset.density = prefs.density;
  root.dataset.reduceMotion = prefs.reduceMotion ? "true" : "false";
  const pct = Math.round((prefs.scale || 1.0) * 100);
  root.style.fontSize = `${pct}%`;
}

export function watchSystemTheme(onChange: () => void): () => void {
  if (typeof window === "undefined" || !window.matchMedia) return () => {};
  const mq = window.matchMedia("(prefers-color-scheme: dark)");
  mq.addEventListener("change", onChange);
  return () => mq.removeEventListener("change", onChange);
}
