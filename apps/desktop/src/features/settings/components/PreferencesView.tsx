import { useEffect, useRef, useState } from "react";
import { MessageSquare, Palette } from "lucide-react";
import { useToast } from "../../../app/ToastProvider";
import { Card, SegmentedControl, Switch } from "../../../components/ui";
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
  const toast = useToast();
  const [prefs, setPrefs] = useState<PreferencesConfig>(preferences ?? DEFAULT_PREFERENCES);
  const prefsRef = useRef<PreferencesConfig>(preferences ?? DEFAULT_PREFERENCES);
  const revRef = useRef(0);
  const inFlightRef = useRef(0);
  const queueRef = useRef<Promise<void>>(Promise.resolve());

  useEffect(() => {
    if (!preferences || inFlightRef.current > 0) return;
    prefsRef.current = preferences;
    setPrefs(preferences);
  }, [preferences]);

  useEffect(() => {
    if (!inTauri || preferences) return;
    let active = true;
    void getPreferences()
      .then((loaded) => {
        if (!active || inFlightRef.current > 0) return;
        prefsRef.current = loaded;
        setPrefs(loaded);
        applyPreferencesToDocument(loaded);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [inTauri, preferences]);

  function commitLocal(next: PreferencesConfig) {
    prefsRef.current = next;
    setPrefs(next);
    applyPreferencesToDocument(next);
    onPreferencesUpdated?.(next);
  }

  function patch(partial: Partial<PreferencesConfig>) {
    const prev = prefsRef.current;
    const next: PreferencesConfig = { ...prev, ...partial };
    commitLocal(next);
    if (!inTauri) return;

    const rev = ++revRef.current;
    inFlightRef.current += 1;

    queueRef.current = queueRef.current.then(async () => {
      try {
        const persisted = await updatePreferences(next);
        if (rev === revRef.current) {
          commitLocal(persisted);
          toast.success("Preferences saved");
        }
      } catch (e) {
        const rolledBack: PreferencesConfig = { ...prefsRef.current };
        for (const key of Object.keys(partial) as Array<keyof PreferencesConfig>) {
          if (rolledBack[key] === next[key]) {
            (rolledBack as unknown as Record<string, unknown>)[key] = prev[key];
          }
        }
        commitLocal(rolledBack);
        toast.error(String(e));
      } finally {
        inFlightRef.current = Math.max(0, inFlightRef.current - 1);
      }
    });
  }

  return (
    <div className="space-y-5">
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
            <label className="mb-1.5 block text-[11px] font-medium text-muted">Theme</label>
            <SegmentedControl<ThemePreference>
              ariaLabel="Theme"
              value={prefs.theme}
              onChange={(theme) => patch({ theme })}
              options={THEMES.map((t) => ({ value: t.id, label: t.label }))}
            />
          </div>

          <div>
            <label className="mb-1.5 block text-[11px] font-medium text-muted">Interface density</label>
            <SegmentedControl<DensityPreference>
              ariaLabel="Interface density"
              value={prefs.density}
              onChange={(density) => patch({ density })}
              options={DENSITIES.map((d) => ({ value: d.id, label: d.label }))}
            />
          </div>

          <div>
            <label className="mb-1.5 block text-[11px] font-medium text-muted">Interface scale</label>
            <SegmentedControl<string>
              ariaLabel="Interface scale"
              value={
                SCALES.find((s) => Math.abs(prefs.scale - s.value) < 0.02)
                  ? String(SCALES.find((s) => Math.abs(prefs.scale - s.value) < 0.02)!.value)
                  : "1"
              }
              onChange={(val) => patch({ scale: Number(val) })}
              options={SCALES.map((s) => ({
                value: String(s.value),
                label: s.label,
                mono: true,
              }))}
            />
          </div>
        </div>

        <div className="flex items-center justify-between gap-4 border-t border-border-subtle pt-3">
          <div>
            <div className="text-xs font-medium text-primary">Reduce motion</div>
            <div className="text-[11px] text-muted">
              Disable animations and transitions across the workspace.
            </div>
          </div>
          <Switch
            label="Reduce motion"
            hideLabel
            checked={prefs.reduceMotion}
            onChange={(next) => patch({ reduceMotion: next })}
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
          <div className="flex items-center justify-between gap-4 px-4 py-3">
            <div>
              <div className="text-xs font-medium text-primary">Enter to send</div>
              <div className="text-[11px] text-muted">
                When off, press Cmd/Ctrl+Enter to send and Enter for newline.
              </div>
            </div>
            <Switch
              label="Enter to send"
              hideLabel
              checked={prefs.chatEnterToSend}
              onChange={(next) => patch({ chatEnterToSend: next })}
            />
          </div>
          <div className="flex items-center justify-between gap-4 px-4 py-3">
            <div>
              <div className="text-xs font-medium text-primary">
                Expand execution summary by default
              </div>
              <div className="text-[11px] text-muted">
                Open model pipeline, token cache, and tool trace details automatically.
              </div>
            </div>
            <Switch
              label="Expand execution summary by default"
              hideLabel
              checked={prefs.chatExpandSummaryByDefault}
              onChange={(next) => patch({ chatExpandSummaryByDefault: next })}
            />
          </div>
          <div className="flex items-center justify-between gap-4 px-4 py-3">
            <div>
              <div className="text-xs font-medium text-primary">
                Default to Temporary Chat
              </div>
              <div className="text-[11px] text-muted">
                Start in Temporary Chat when NEXUS opens. Chat history and note and task writes are disabled in this mode.
              </div>
            </div>
            <Switch
              label="Default to Temporary Chat"
              hideLabel
              checked={prefs.defaultTemporaryChat}
              onChange={(next) => patch({ defaultTemporaryChat: next })}
            />
          </div>
        </div>
      </Card>

      <ShortcutRecorder
        shortcut={prefs.quickBarShortcut}
        onUpdated={(next) => {
          prefsRef.current = next;
          setPrefs(next);
          onPreferencesUpdated?.(next);
        }}
      />
    </div>
  );
}
