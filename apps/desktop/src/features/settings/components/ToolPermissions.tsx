import { PolicyBadge, Select } from "../../../components/ui";
import { type ToolPermission } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";

export function ToolPermissions({ model }: { model: PluginsConnectionsModel }) {
  const { setDraft, draft, modalTools, loadingTools, toolsError } = model;
  if (!draft) return null;
  return (
    <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Tool Permissions
          </div>
          <p className="mt-0.5 text-xs text-secondary">
            Controls whether each MCP tool executes automatically,
            pauses in Approvals, or is blocked.
          </p>
        </div>
        <div className="flex items-center gap-2 text-xs">
          <span className="text-muted">Default:</span>
          <Select
            ariaLabel="Default tool permission"
            size="sm"
            align="right"
            className="w-28"
            value={draft.defaultPermission}
            onChange={(val) =>
              setDraft({
                ...draft,
                defaultPermission: val as ToolPermission,
              })
            }
            options={[
              { value: "allow", label: "Allow", dot: "mint" },
              { value: "ask", label: "Ask", dot: "amber" },
              { value: "deny", label: "Deny", dot: "danger" },
            ]}
          />
        </div>
      </div>

      {loadingTools ? (
        <p className="text-xs text-secondary">
          Discovering MCP tools…
        </p>
      ) : (
        <>
          {toolsError && (
            <div className="rounded-lg border border-amber/30 bg-amber-bg px-3 py-2 font-mono text-[11px] text-amber">
              Could not query live tools ({toolsError}). Showing saved
              permission overrides.
            </div>
          )}
          <div className="divide-y divide-border-subtle overflow-hidden rounded-lg border border-border-subtle bg-surface">
            {modalTools.length === 0 ? (
              <div className="px-3 py-3 text-xs text-muted">
                No tools discovered yet. Save configuration and run
                Test connection.
              </div>
            ) : (
              modalTools.map((tool) => {
                const current =
                  draft.permissions[tool.name] ??
                  draft.defaultPermission;
                return (
                  <div
                    key={tool.name}
                    className="flex flex-wrap items-center justify-between gap-3 px-3 py-2.5"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="font-mono text-xs font-medium text-primary">
                          {tool.name}
                        </span>
                        <PolicyBadge
                          policy={current}
                        />
                      </div>
                      {tool.description && (
                        <p className="mt-0.5 text-[11px] text-secondary">
                          {tool.description}
                        </p>
                      )}
                    </div>

                    <div className="inline-flex rounded-lg border border-border-subtle bg-canvas p-0.5">
                      {(["allow", "ask", "deny"] as const).map(
                        (perm) => {
                          const selected = current === perm;
                          const activeClass =
                            perm === "allow"
                              ? "bg-mint-bg text-mint"
                              : perm === "ask"
                                ? "bg-amber-bg text-amber"
                                : "bg-danger-bg text-danger";
                          return (
                            <button
                              key={perm}
                              type="button"
                              onClick={() =>
                                setDraft({
                                  ...draft,
                                  permissions: {
                                    ...draft.permissions,
                                    [tool.name]: perm,
                                  },
                                })
                              }
                              className={`rounded-md px-2.5 py-1 text-[11px] font-medium capitalize transition-colors ${
                                selected
                                  ? activeClass
                                  : "text-muted hover:text-primary"
                              }`}
                            >
                              {perm}
                            </button>
                          );
                        },
                      )}
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </>
      )}
    </div>
  );
}
