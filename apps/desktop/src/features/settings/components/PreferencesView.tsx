import { useEffect, useState } from "react";
import { MessageSquare, Palette } from "lucide-react";
import { Card, ToggleSwitch } from "../../../components/ui";
import { applyPreferencesToDocument, DEFAULT_PREFERENCES } from "../../../lib/preferences";
import type { DensityPreference, PreferencesConfig, ThemePreference } from "../../../types";
import { getPreferences, isTauriRuntime, updatePreferences } from "../api";
import { ShortcutRecorder } from "./ShortcutRecorder";

const THEMES: Array<{ id: ThemePreference; label: string }> = [
  { id: "dark", label: "Dark" },
  { id: "light", label: "Light" },
  { id: "system", label: "System" },
];

const DENSITIES: Array<{ id: DensityPreference; label: string }> = [
  { id: "comfortable", label: "Comfortable" },
  { id: "compact", label: "Compact" },
];

const SCALES = [
  { value: 0.9, label: "90%" },
  { value: 1.0, label: "100%" },
  { value: 1.1, label: "110%" },
];

export function PreferencesView({
  preferences,
  onPreferencesUpdated,
}: {
  preferences?: PreferencesConfig;
  onPreferencesUpdated?: (next: PreferencesConfig) => void;
}) {
  const inTauri = isTauriRuntime();
  const [prefs, setPrefs] = useState<PreferencesConfig>(preferences ?? DEFAULT_PREFERENCES);
  const [error, setError] = useState<string | null>(null);
  const [savedNotice, setSavedNotice] = useState<string | null>(null);

  useEffect(() => {
    if (preferences) setPrefs(preferences);
  }, [preferences]);

  useEffect(() => {
    if (!inTauri || preferences) return;
    void getPreferences()
      .then((loaded) => {
        setPrefs(loaded);
        applyPreferencesToDocument(loaded);
      })
      .catch(() => {});
  }, [inTauri, preferences]);

  async function patch(partial: Partial<PreferencesConfig>) {
    const next: PreferencesConfig = { ...prefs, ...partial };
    setPrefs(next);
    applyPreferencesToDocument(next);
    onPreferencesUpdated?.(next);
    setError(null);
    setSavedNotice(null);
    if (!inTauri) return;
    try {
      const persisted = await updatePreferences(next);
      setPrefs(persisted);
      applyPreferencesToDocument(persisted);
      onPreferencesUpdated?.(persisted);
      setSavedNotice("Preferences saved to config.jsonc.");
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="space-y-5">
      {error && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
          {error}
        </div>
      )}
      {savedNotice && (
        <div className="rounded-xl border border-mint/30 bg-mint-bg px-4 py-2 text-xs text-mint">
          {savedNotice}
        </div>
      )}

      <Card variant="form">
        <div className="flex items-center gap-2">
          <Palette className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">Appearance</h2>
            <p className="text-xs text-secondary">
              Changes preview instantly and persist in plaintext <code className="font-mono text-primary">config.jsonc</code>.
            </p>
          </div>
        </div>

        <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
          <div>
            <label className="block text-[11px] font-medium text-muted">Theme</label>
            <div className="mt-1.5 grid grid-cols-3 rounded-lg border border-border-subtle bg-canvas p-0.5">
              {THEMES.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => void patch({ theme: t.id })}
                  className={`rounded-md px-2 py-1.5 text-xs font-medium transition-colors ${
                    prefs.theme === t.id
                      ? "bg-mint-bg text-mint"
                      : "text-secondary hover:text-primary"
                  }`}
                >
                  {t.label}
                </button>
              ))}
            </div>
          </div>

          <div>
            <label className="block text-[11px] font-medium text-muted">Interface density</label>
            <div className="mt-1.5 grid grid-cols-2 rounded-lg border border-border-subtle bg-canvas p-0.5">
              {DENSITIES.map((d) => (
                <button
                  key={d.id}
                  type="button"
                  onClick={() => void patch({ density: d.id })}
                  className={`rounded-md px-2 py-1.5 text-xs font-medium transition-colors ${
                    prefs.density === d.id
                      ? "bg-mint-bg text-mint"
                      : "text-secondary hover:text-primary"
                  }`}
                >
                  {d.label}
                </button>
              ))}
            </div>
          </div>

          <div>
            <label className="block text-[11px] font-medium text-muted">Interface scale</label>
            <div className="mt-1.5 grid grid-cols-3 rounded-lg border border-border-subtle bg-canvas p-0.5">
              {SCALES.map((s) => (
                <button
                  key={s.value}
                  type="button"
                  onClick={() => void patch({ scale: s.value })}
                  className={`rounded-md px-2 py-1.5 font-mono text-xs font-medium transition-colors ${
                    Math.abs(prefs.scale - s.value) < 0.02
                      ? "bg-mint-bg text-mint"
                      : "text-secondary hover:text-primary"
                  }`}
                >
                  {s.label}
                </button>
              ))}
            </div>
          </div>
        </div>

        <div className="flex items-center justify-between border-t border-border-subtle pt-3">
          <div>
            <div className="text-xs font-medium text-primary">Reduce motion</div>
            <div className="text-[11px] text-muted">
              Disable animations and transitions across the workspace.
            </div>
          </div>
          <ToggleSwitch
            label="Reduce motion"
            checked={prefs.reduceMotion}
            onChange={(next) => void patch({ reduceMotion: next })}
          />
        </div>
      </Card>

      <Card variant="form">
        <div className="flex items-center gap-2">
          <MessageSquare className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">Chat Experience</h2>
            <p className="text-xs text-secondary">
              Tailor composer keyboard behavior and message defaults.
            </p>
          </div>
        </div>

        <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
          <div className="flex items-center justify-between px-4 py-3">
            <div>
              <div className="text-xs font-medium text-primary">Enter to send</div>
              <div className="text-[11px] text-muted">
                When off, press Cmd/Ctrl+Enter to send and Enter for newline.
              </div>
            </div>
            <ToggleSwitch
              label="Enter to send"
              checked={prefs.chatEnterToSend}
              onChange={(next) => void patch({ chatEnterToSend: next })}
            />
          </div>
          <div className="flex items-center justify-between px-4 py-3">
            <div>
              <div className="text-xs font-medium text-primary">
                Expand execution summary by default
              </div>
              <div className="text-[11px] text-muted">
                Open model pipeline, token cache, and tool trace details automatically.
              </div>
            </div>
            <ToggleSwitch
              label="Expand execution summary by default"
              checked={prefs.chatExpandSummaryByDefault}
              onChange={(next) => void patch({ chatExpandSummaryByDefault: next })}
            />
          </div>
          <div className="flex items-center justify-between px-4 py-3">
            <div>
              <div className="text-xs font-medium text-primary">
                Default to Temporary Chat
              </div>
              <div className="text-[11px] text-muted">
                Skip persisting new chat sessions to SQLite and Personal Brain.
              </div>
            </div>
            <ToggleSwitch
              label="Default to Temporary Chat"
              checked={prefs.defaultTemporaryChat}
              onChange={(next) => void patch({ defaultTemporaryChat: next })}
            />
          </div>
        </div>
      </Card>

      <ShortcutRecorder
        shortcut={prefs.quickBarShortcut}
        onUpdated={(next) => {
          setPrefs(next);
          onPreferencesUpdated?.(next);
        }}
      />
    </div>
  );
}
