import { Plus, Trash2 } from "lucide-react";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";

export function StdioFields({ model }: { model: PluginsConnectionsModel }) {
  const { setDraft, draft } = model;
  if (!draft) return null;
  return (
    <div className="space-y-3.5">
      <div className="text-xs font-medium text-muted">Stdio transport</div>

      <div className="space-y-3">
        <div>
          <label className="block text-xs text-secondary">Command</label>
          <input
            type="text"
            value={draft.command}
            onChange={(e) => setDraft({ ...draft, command: e.target.value })}
            placeholder="e.g. npx or /usr/local/bin/gmail-mcp"
            className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
          />
        </div>
        <div>
          <label className="block text-xs text-secondary">Arguments</label>
          <input
            type="text"
            value={draft.argsText}
            onChange={(e) => setDraft({ ...draft, argsText: e.target.value })}
            placeholder="e.g. -y @modelcontextprotocol/server-gmail"
            className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
          />
        </div>
      </div>

      <div>
        <div className="flex items-center justify-between gap-2">
          <label className="text-xs text-secondary">
            Environment variables{" "}
            <span className="font-mono text-[11px] text-muted">
              ({"{env:VAR_NAME}"})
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
            className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
          >
            <Plus className="h-3 w-3" strokeWidth={1.75} />
            <span>Add</span>
          </button>
        </div>

        {draft.envRows.length === 0 ? (
          <p className="mt-1 text-xs text-muted">No custom variables configured.</p>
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
                  className="h-8 w-36 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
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
                  className="h-8 min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
                />
                <button
                  type="button"
                  onClick={() => {
                    const next = draft.envRows.filter((_, i) => i !== idx);
                    setDraft({ ...draft, envRows: next });
                  }}
                  className="rounded-lg p-1.5 text-muted transition-colors hover:bg-danger-bg hover:text-danger"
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
