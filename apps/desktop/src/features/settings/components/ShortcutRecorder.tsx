import { useState } from "react";
import { Keyboard } from "lucide-react";
import { Button, Card } from "../../../components/ui";
import { isTauriRuntime, updateQuickbarShortcut } from "../api";
import type { PreferencesConfig } from "../../../types";

const IN_APP_SHORTCUTS = [
  { keys: "⌘K / Ctrl+K", label: "Open Command Palette / Quick Ask" },
  { keys: "⌘N / Ctrl+N", label: "Start New Chat" },
  { keys: "⌘, / Ctrl+,", label: "Open Settings" },
];

function eventToTauriShortcut(e: React.KeyboardEvent<HTMLInputElement>): string | null {
  const key = e.key;
  if (["Shift", "Control", "Alt", "Meta"].includes(key)) return null;
  const parts: string[] = [];
  if (e.metaKey || e.ctrlKey) parts.push("CommandOrControl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  if (parts.length === 0) return null;
  const normalized = key === " " ? "Space" : key.length === 1 ? key.toUpperCase() : key;
  parts.push(normalized);
  return parts.join("+");
}

export function ShortcutRecorder({
  shortcut,
  onUpdated,
}: {
  shortcut: string;
  onUpdated: (next: PreferencesConfig) => void;
}) {
  const inTauri = isTauriRuntime();
  const [recording, setRecording] = useState(false);
  const [draft, setDraft] = useState(shortcut);
  const [saving, setSaving] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function save(nextShortcut: string) {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      if (!inTauri) {
        setDraft(nextShortcut);
        setNotice("Preview updated (desktop runtime required to bind OS shortcut).");
        return;
      }
      const updated = await updateQuickbarShortcut(nextShortcut);
      setDraft(updated.quickBarShortcut);
      onUpdated(updated);
      setNotice(`Global Quick Bar shortcut updated to ${updated.quickBarShortcut}.`);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
      setRecording(false);
    }
  }

  return (
    <Card variant="form">
      <div className="flex items-center gap-2">
        <Keyboard className="h-4 w-4 text-mint" strokeWidth={1.75} />
        <div>
          <h2 className="text-sm font-medium text-primary">Keyboard Shortcuts</h2>
          <p className="text-xs text-secondary">
            Rebind the Global Quick Bar OS shortcut with automatic rollback on conflicts.
          </p>
        </div>
      </div>

      {error && (
        <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
          {error}
        </div>
      )}
      {notice && (
        <div className="rounded-lg border border-mint/30 bg-mint-bg px-3 py-2 text-xs text-mint">
          {notice}
        </div>
      )}

      <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-border-subtle bg-canvas p-3.5">
        <div>
          <div className="text-xs font-medium text-primary">Global Quick Bar</div>
          <div className="text-[11px] text-muted">
            Summon Quick Bar from anywhere on your desktop.
          </div>
        </div>
        <div className="flex items-center gap-2">
          <input
            type="text"
            readOnly
            value={recording ? "Press key combo…" : draft}
            data-shortcut-recorder={recording ? "true" : undefined}
            onFocus={() => setRecording(true)}
            onBlur={() => setRecording(false)}
            onKeyDown={(e) => {
              if (!recording) return;
              e.preventDefault();
              e.stopPropagation();
              if (e.key === "Escape") {
                setRecording(false);
                return;
              }
              const combo = eventToTauriShortcut(e);
              if (combo) setDraft(combo);
            }}
            aria-label="Global Quick Bar shortcut recorder"
            className="w-56 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-center font-mono text-xs text-primary focus:border-mint focus:outline-none"
          />
          <Button
            variant="primarySmall"
            disabled={saving || draft === shortcut}
            onClick={() => void save(draft)}
          >
            {saving ? "Binding…" : "Save"}
          </Button>
          {draft !== "CommandOrControl+Shift+Space" && (
            <Button
              variant="secondary"
              disabled={saving}
              onClick={() => void save("CommandOrControl+Shift+Space")}
            >
              Reset
            </Button>
          )}
        </div>
      </div>

      <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
        {IN_APP_SHORTCUTS.map((item) => (
          <div key={item.keys} className="flex items-center justify-between px-4 py-2.5 text-xs">
            <span className="text-secondary">{item.label}</span>
            <kbd className="rounded border border-border-strong bg-surface px-2 py-0.5 font-mono text-[11px] text-primary">
              {item.keys}
            </kbd>
          </div>
        ))}
      </div>
    </Card>
  );
}
