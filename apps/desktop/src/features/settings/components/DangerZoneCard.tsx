import { useState } from "react";
import { AlertTriangle, Trash2 } from "lucide-react";
import { Button, Card, Modal } from "../../../components/ui";
import { SettingsGroup, SettingsRow } from "./SettingsPrimitives";

const CONFIRM_PHRASE = "DELETE NEXUS DATA";

export function DangerZoneCard({
  inTauri,
  busy,
  onClearCache,
  onDeleteAll,
}: {
  inTauri: boolean;
  busy: boolean;
  onClearCache: () => void;
  onDeleteAll: (phrase: string) => Promise<void>;
}) {
  const [modalOpen, setModalOpen] = useState(false);
  const [phrase, setPhrase] = useState("");
  const [deleting, setDeleting] = useState(false);

  async function confirmWipe() {
    setDeleting(true);
    try {
      await onDeleteAll(phrase);
      setModalOpen(false);
      setPhrase("");
    } finally {
      setDeleting(false);
    }
  }

  return (
    <>
      <SettingsGroup title="Maintenance & danger zone" danger className="mt-8">
        <SettingsRow
          label="Clear temporary cache"
          description="Removes transient cache files without touching Brain, Agents, or SQLite data."
          control={
            <Button
              variant="secondary"
              disabled={!inTauri || busy}
              onClick={onClearCache}
            >
              Clear cache
            </Button>
          }
        />

        <SettingsRow
          label={<span className="text-danger">Delete all local data</span>}
          description="Stops active tasks and wipes only the NEXUS config directory (never external git repos)."
          control={
            <button
              type="button"
              disabled={!inTauri || busy}
              onClick={() => setModalOpen(true)}
              className="inline-flex items-center gap-1.5 rounded-lg bg-danger px-3.5 py-2 text-xs font-semibold text-danger-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Delete all data</span>
            </button>
          }
        />
      </SettingsGroup>

      {modalOpen && (
        <Modal
          variant="settings"
          role="dialog"
          aria-modal="true"
          aria-label="Delete all local data"
        >
          <div className="w-full max-w-md">
            <Card variant="form">
              <div className="space-y-4">
                <div className="flex items-center gap-2 text-danger">
                  <AlertTriangle className="h-5 w-5" strokeWidth={1.75} />
                  <h3 className="text-sm font-semibold">Confirm local data wipe</h3>
                </div>
                <p className="text-xs leading-relaxed text-secondary">
                  This permanently deletes <code className="font-mono text-primary">config.jsonc</code>,{" "}
                  <code className="font-mono text-primary">auth.json</code>,{" "}
                  <code className="font-mono text-primary">brain/</code>,{" "}
                  <code className="font-mono text-primary">agents/</code>, and{" "}
                  <code className="font-mono text-primary">nexus.db</code> inside the NEXUS XDG directory.
                  External project repositories are never modified.
                </p>
                <div>
                  <label className="block text-[11px] text-muted">
                    Type <code className="font-mono text-danger">{CONFIRM_PHRASE}</code> to confirm
                  </label>
                  <input
                    type="text"
                    value={phrase}
                    onChange={(e) => setPhrase(e.target.value)}
                    placeholder={CONFIRM_PHRASE}
                    className="mt-1.5 h-9 w-full rounded-lg border border-danger/40 bg-surface-recessed px-3 font-mono text-xs text-primary outline-none"
                  />
                </div>
                <div className="flex items-center justify-end gap-2 border-t border-border-subtle pt-3">
                  <Button
                    variant="secondary"
                    disabled={deleting}
                    onClick={() => {
                      setModalOpen(false);
                      setPhrase("");
                    }}
                  >
                    Cancel
                  </Button>
                  <button
                    type="button"
                    disabled={deleting || phrase !== CONFIRM_PHRASE}
                    onClick={() => void confirmWipe()}
                    className="rounded-lg bg-danger px-3 py-1.5 text-xs font-semibold text-danger-text transition-opacity hover:opacity-90 disabled:opacity-40"
                  >
                    {deleting ? "Deleting…" : "Wipe local data"}
                  </button>
                </div>
              </div>
            </Card>
          </div>
        </Modal>
      )}
    </>
  );
}
