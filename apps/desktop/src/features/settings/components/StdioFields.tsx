import { Plus, Trash2 } from "lucide-react";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";

export function StdioFields({ model }: { model: PluginsConnectionsModel }) {
  const { setDraft, draft } = model;
  if (!draft) return null;
  return (
    <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
        Stdio Transport
      </div>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div>
          <label className="block text-xs font-medium text-secondary">
            Command
          </label>
          <input
            type="text"
            value={draft.command}
            onChange={(e) =>
              setDraft({ ...draft, command: e.target.value })
            }
            placeholder="e.g. npx or /usr/local/bin/gmail-mcp"
            className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
          />
        </div>
        <div>
          <label className="block text-xs font-medium text-secondary">
            Arguments
          </label>
          <input
            type="text"
            value={draft.argsText}
            onChange={(e) =>
              setDraft({ ...draft, argsText: e.target.value })
            }
            placeholder="e.g. -y @modelcontextprotocol/server-gmail"
            className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
          />
        </div>
      </div>

      {/* Environment variables */}
      <div className="pt-1">
        <div className="flex items-center justify-between">
          <label className="text-xs font-medium text-secondary">
            Environment Variables{" "}
            <span className="font-mono text-[11px] text-muted">
              (supports {"{env:VAR_NAME}"})
            </span>
          </label>
          <button
            type="button"
            onClick={() =>
              setDraft({
                ...draft,
                envRows: [...draft.envRows, { key: "", value: "" }],
              })
            }
            className="inline-flex items-center gap-1 rounded-md border border-border-subtle bg-surface px-2 py-1 text-[11px] font-medium text-secondary hover:border-border-strong hover:text-primary"
          >
            <Plus className="h-3 w-3" strokeWidth={1.75} />
            Add variable
          </button>
        </div>

        {draft.envRows.length === 0 ? (
          <p className="mt-1.5 text-xs text-muted">
            No custom environment variables configured.
          </p>
        ) : (
          <div className="mt-2 space-y-2">
            {draft.envRows.map((row, idx) => (
              <div key={idx} className="flex items-center gap-2">
                <input
                  type="text"
                  value={row.key}
                  onChange={(e) => {
                    const next = [...draft.envRows];
                    next[idx] = { ...row, key: e.target.value };
                    setDraft({ ...draft, envRows: next });
                  }}
                  placeholder="ENV_KEY"
                  className="w-44 rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                />
                <input
                  type="text"
                  value={row.value}
                  onChange={(e) => {
                    const next = [...draft.envRows];
                    next[idx] = { ...row, value: e.target.value };
                    setDraft({ ...draft, envRows: next });
                  }}
                  placeholder="{env:MY_SECRET}"
                  className="flex-1 rounded-lg border border-border-subtle bg-surface px-2.5 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                />
                <button
                  type="button"
                  onClick={() => {
                    const next = draft.envRows.filter(
                      (_, i) => i !== idx,
                    );
                    setDraft({ ...draft, envRows: next });
                  }}
                  className="rounded-lg p-1.5 text-muted hover:bg-danger-bg hover:text-danger"
                  aria-label="Remove variable"
                >
                  <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                </button>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
