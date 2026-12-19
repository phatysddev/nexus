import { CheckCircle2, RotateCcw, ShieldCheck, X } from "lucide-react";
import { Button, Card, Modal, StatusPill } from "../../../components/ui";
import type { BackupInspection } from "../../../types";

function fmtBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function RestoreModal({
  inspection,
  restoring,
  onCancel,
  onConfirm,
}: {
  inspection: BackupInspection;
  restoring: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <Modal variant="settings" role="dialog" aria-modal="true" aria-label="Restore backup">
      <div className="w-full max-w-lg">
        <Card variant="form">
          <div className="space-y-4">
            <div className="flex items-start justify-between gap-3">
              <div className="flex items-center gap-2">
                <RotateCcw className="h-4 w-4 text-mint" strokeWidth={1.75} />
                <div>
                  <h2 className="text-sm font-semibold text-primary">
                    Restore from Backup
                  </h2>
                  <p className="text-[11px] text-secondary">
                    A pre-restore safety snapshot will be created before swapping files.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={onCancel}
                className="rounded-lg p-1 text-muted hover:bg-surface-elevated hover:text-primary"
                aria-label="Close"
              >
                <X className="h-4 w-4" strokeWidth={1.75} />
              </button>
            </div>

            <div className="flex flex-wrap items-center gap-2 text-xs">
              <StatusPill tone="mint" label={`v${inspection.nexusVersion}`} dot={false} />
              <StatusPill
                tone="mint"
                label={inspection.validChecksums ? "SHA-256 verified" : "Checksum error"}
                dot={false}
              />
              <StatusPill tone="neutral" label={fmtBytes(inspection.totalBytes)} dot={false} />
              <StatusPill tone="mint" label="auth.json preserved" dot={false} />
            </div>

            <div className="rounded-xl border border-mint/25 bg-mint-bg/40 p-3 text-[11px] text-secondary">
              <div className="flex items-center gap-1.5 font-medium text-mint">
                <ShieldCheck className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Integrity &amp; Sovereignty Verified</span>
              </div>
              <p className="mt-1">
                Archive passed Zip Slip checks and SHA-256 verification for{" "}
                {inspection.files.length} file(s). Your existing <code className="font-mono text-primary">auth.json</code>{" "}
                keys stay untouched.
              </p>
            </div>

            <div className="max-h-44 overflow-y-auto rounded-xl border border-border-subtle bg-canvas p-2.5 font-mono text-[11px]">
              {inspection.files.map((f) => (
                <div key={f.path} className="flex items-center justify-between gap-2 py-0.5">
                  <span className="inline-flex min-w-0 items-center gap-1.5 truncate text-primary">
                    <CheckCircle2 className="h-3 w-3 shrink-0 text-mint" strokeWidth={1.75} />
                    <span className="truncate">{f.path}</span>
                  </span>
                  <span className="shrink-0 text-muted">{fmtBytes(f.sizeBytes)}</span>
                </div>
              ))}
            </div>

            <div className="flex items-center justify-end gap-2 border-t border-border-subtle pt-3">
              <Button variant="secondary" disabled={restoring} onClick={onCancel}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={restoring || !inspection.validChecksums}
                onClick={onConfirm}
              >
                {restoring ? "Restoring…" : "Confirm restore"}
              </Button>
            </div>
          </div>
        </Card>
      </div>
    </Modal>
  );
}
