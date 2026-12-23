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
  const nextTheme = resolveTheme(prefs.theme);
  if (root.getAttribute("data-theme") !== nextTheme) {
    root.dataset.theme = nextTheme;
  }
  if (root.getAttribute("data-density") !== prefs.density) {
    root.dataset.density = prefs.density;
  }
  const nextReduceMotion = prefs.reduceMotion ? "true" : "false";
  if (root.getAttribute("data-reduce-motion") !== nextReduceMotion) {
    root.dataset.reduceMotion = nextReduceMotion;
  }
  const nextFontSize = `${Math.round((prefs.scale || 1.0) * 100)}%`;
  if (root.style.fontSize !== nextFontSize) {
    root.style.fontSize = nextFontSize;
  }
}

export function watchSystemTheme(onChange: () => void): () => void {
  if (typeof window === "undefined" || !window.matchMedia) return () => {};
  const mq = window.matchMedia("(prefers-color-scheme: dark)");
  mq.addEventListener("change", onChange);
  return () => mq.removeEventListener("change", onChange);
}
