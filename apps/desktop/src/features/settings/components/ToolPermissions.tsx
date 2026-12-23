import { Select } from "../../../components/ui";
import { type ToolPermission } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";

const PERMISSION_OPTIONS = [
  { value: "allow", label: "Allow", dot: "mint" as const },
  { value: "ask", label: "Ask", dot: "amber" as const },
  { value: "deny", label: "Deny", dot: "danger" as const },
];

export function ToolPermissions({ model }: { model: PluginsConnectionsModel }) {
  const { setDraft, draft, modalTools, loadingTools, toolsError } = model;
  if (!draft) return null;

  return (
    <div className="space-y-2.5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-xs font-medium text-muted">Tool permissions</div>
          <p className="mt-0.5 text-xs text-muted">
            Choose automatic execution, approval prompt, or block per tool.
          </p>
        </div>
        <div className="flex items-center gap-1.5 text-xs text-muted">
          <span>Default</span>
          <Select
            ariaLabel="Default tool permission"
            size="sm"
            align="right"
            className="w-[106px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
            value={draft.defaultPermission}
            onChange={(val) =>
              setDraft({ ...draft, defaultPermission: val as ToolPermission })
            }
            options={PERMISSION_OPTIONS}
          />
        </div>
      </div>

      {loadingTools ? (
        <p className="py-3 text-xs text-muted">Discovering MCP tools…</p>
      ) : (
        <>
          {toolsError && (
            <p className="font-mono text-[11px] text-amber">
              Could not query live tools ({toolsError}). Showing saved overrides.
            </p>
          )}
          <div className="divide-y divide-border-subtle border-t border-border-subtle">
            {modalTools.length === 0 ? (
              <div className="py-4 text-xs text-muted">
                No tools discovered yet. Save configuration and run Test connection.
              </div>
            ) : (
              modalTools.map((tool) => {
                const current = draft.permissions[tool.name] ?? draft.defaultPermission;
                return (
                  <div
                    key={tool.name}
                    className="flex items-center justify-between gap-3 py-2.5"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="truncate font-mono text-xs font-medium text-primary">
                        {tool.name}
                      </div>
                      {tool.description && (
                        <p className="mt-0.5 truncate text-[11px] text-muted">
                          {tool.description}
                        </p>
                      )}
                    </div>
                    <Select
                      ariaLabel={`Permission for ${tool.name}`}
                      size="sm"
                      align="right"
                      className="w-[104px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
                      value={current}
                      onChange={(val) =>
                        setDraft({
                          ...draft,
                          permissions: {
                            ...draft.permissions,
                            [tool.name]: val as ToolPermission,
                          },
                        })
                      }
                      options={PERMISSION_OPTIONS}
                    />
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
