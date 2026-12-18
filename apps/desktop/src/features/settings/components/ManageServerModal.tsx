import { Activity, X } from "lucide-react";
import { Button, Modal, ToggleSwitch } from "../../../components/ui";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { StdioFields } from "./StdioFields";
import { ToolPermissions } from "./ToolPermissions";

export function ManageServerModal({ model }: { model: PluginsConnectionsModel }) {
  const {
    testingId, setManagingServer, managingServer, setDraft,
    draft, saving, saveMessage, handleTestConnection,
    handleSaveDraft,
  } = model;
  if (!managingServer || !draft) return null;
  return (
    <Modal
      variant="settings"
      role="dialog"
      aria-modal="true"
      aria-label={`Manage ${managingServer.label}`}
   >
      <div className="flex max-h-[90vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-border-strong bg-surface shadow-2xl">
        {/* Modal Header */}
        <div className="flex items-center justify-between border-b border-border-subtle px-5 py-4">
          <div>
            <div className="flex items-center gap-2">
              <h3 className="text-base font-semibold text-primary">
                Manage {managingServer.label}
              </h3>
              <span className="rounded-full border border-border-subtle bg-canvas px-2 py-0.5 font-mono text-[11px] text-muted">
                {managingServer.id}
              </span>
            </div>
            <p className="mt-0.5 text-xs text-secondary">
              Configure transport, environment interpolation, and per-tool
              governed autonomy policies.
            </p>
          </div>
          <button
            type="button"
            onClick={() => {
              setManagingServer(null);
              setDraft(null);
            }}
            className="rounded-lg p-1.5 text-muted transition-colors hover:bg-surface-elevated hover:text-primary"
            aria-label="Close"
          >
            <X className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>

        {/* Modal Body */}
        <div className="flex-1 space-y-5 overflow-y-auto px-5 py-4">
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
              <div>
                <div className="text-[13px] font-medium text-primary">
                  Enabled
                </div>
                <div className="text-[11px] text-muted">
                  Allow agents to access this server
                </div>
              </div>
              <ToggleSwitch
                checked={draft.enabled}
                onChange={(enabled) => setDraft({ ...draft, enabled })}
              />
            </div>

            <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
              <div>
                <div className="text-[13px] font-medium text-primary">
                  Synthetic / Mock mode
                </div>
                <div className="text-[11px] text-muted">
                  Offline fixtures without live credentials
                </div>
              </div>
              <ToggleSwitch
                checked={draft.synthetic}
                onChange={(synthetic) => setDraft({ ...draft, synthetic })}
              />
            </div>
          </div>

          {/* Stdio Command & Args */}
          <StdioFields model={model} />

          {/* Per-Tool Permissions */}
          <ToolPermissions model={model} />

          {saveMessage && (
            <div
              className={`rounded-lg border px-3 py-2 font-mono text-xs ${
                saveMessage.startsWith("Error")
                  ? "border-danger/30 bg-danger-bg text-danger"
                  : "border-mint/30 bg-mint-bg text-mint"
              }`}
            >
              {saveMessage}
            </div>
          )}
        </div>

        {/* Modal Footer */}
        <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border-subtle px-5 py-3.5">
          <Button
            onClick={() => void handleTestConnection(managingServer.id)}
            disabled={testingId === managingServer.id}
            variant="outlinedAction"
         >
            <Activity
              className="h-3.5 w-3.5 text-mint"
              strokeWidth={1.75}
            />
            {testingId === managingServer.id
              ? "Testing…"
              : "Test connection"}
          </Button>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => {
                setManagingServer(null);
                setDraft(null);
              }}
              className="rounded-lg border border-border-subtle bg-canvas px-3.5 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
            >
              Close
            </button>
            <button
              type="button"
              onClick={() => void handleSaveDraft()}
              disabled={saving}
              className="rounded-lg bg-mint px-4 py-1.5 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              {saving ? "Saving…" : "Save changes"}
            </button>
          </div>
        </div>
      </div>
    </Modal>
  );
}
