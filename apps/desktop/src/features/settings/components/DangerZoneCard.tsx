import { useState } from "react";
import { AlertTriangle, Trash2 } from "lucide-react";
import { Button, Card, Modal } from "../../../components/ui";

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
      <div className="space-y-3 rounded-xl border border-danger/35 bg-danger-bg p-5">
        <div className="flex items-center gap-2 text-danger">
          <AlertTriangle className="h-4 w-4" strokeWidth={1.75} />
          <h2 className="text-sm font-semibold">Danger Zone</h2>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-danger/25 bg-canvas/80 px-4 py-3">
          <div>
            <div className="text-xs font-medium text-primary">Clear temporary cache</div>
            <div className="text-[11px] text-secondary">
              Removes transient cache files without touching Brain, Agents, or SQLite data.
            </div>
          </div>
          <Button variant="secondary" disabled={!inTauri || busy} onClick={onClearCache}>
            <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Clear temporary cache</span>
          </Button>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-danger/35 bg-canvas/80 px-4 py-3">
          <div>
            <div className="text-xs font-medium text-danger">Delete all local data</div>
            <div className="text-[11px] text-secondary">
              Stops active tasks and wipes only the NEXUS config directory (never external git repos).
            </div>
          </div>
          <button
            type="button"
            disabled={!inTauri || busy}
            onClick={() => setModalOpen(true)}
            className="inline-flex items-center gap-1.5 rounded-lg bg-danger px-3 py-1.5 text-xs font-semibold text-danger-text transition-opacity hover:opacity-90 disabled:opacity-50"
          >
            <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Delete all local data</span>
          </button>
        </div>
      </div>

      {modalOpen && (
        <Modal variant="settings" role="dialog" aria-modal="true" aria-label="Delete all local data">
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
                    className="mt-1.5 w-full rounded-lg border border-danger/40 bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:outline-none"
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
                    className="rounded-lg bg-danger px-3 py-1.5 text-xs font-semibold text-danger-text hover:opacity-90 disabled:opacity-40"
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
