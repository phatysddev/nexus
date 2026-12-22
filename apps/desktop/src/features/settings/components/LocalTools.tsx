import { PolicyBadge, Select, StatusPill, Switch } from "../../../components/ui";
import { type BuiltinToolInfo, type ToolPermission } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { localToolIcon } from "./pluginIcons";

function toActionPolicy(perm: ToolPermission) {
  if (perm === "allow") return "allowed" as const;
  if (perm === "deny") return "denied" as const;
  return "ask" as const;
}

type ToolGroupKey = "Read" | "Internal Write" | "Creative" | "Coding";

function groupForTool(tool: BuiltinToolInfo): ToolGroupKey {
  if (tool.category === "Creative" || tool.category === "Coding") return tool.category;
  if (tool.mutating) return "Internal Write";
  return "Read";
}

export function LocalTools({ model }: { model: PluginsConnectionsModel }) {
  const {
    filteredLocalTools,
    builtinTools,
    savingBuiltins,
    handleToggleBuiltinTools,
    handleSetBuiltinToolPolicy,
  } = model;
  const generalTools = filteredLocalTools.filter((t) => t.scope === "general_chat");
  const externalTools = filteredLocalTools.filter((t) => t.scope === "external_only");
  const enabled = builtinTools?.enableBuiltinTools ?? true;
  const groupedBuiltins: { label: ToolGroupKey; items: BuiltinToolInfo[] }[] = (
    ["Read", "Internal Write", "Creative", "Coding"] as const
  )
    .map((label) => ({
      label,
      items: (builtinTools?.tools ?? []).filter((t) => groupForTool(t) === label),
    }))
    .filter((group) => group.items.length > 0);

  return (
    <div className="space-y-5">
      {generalTools.length > 0 && (
        <section className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                ACTIVE GENERAL CHAT TOOLS
              </h2>
              <p className="mt-0.5 text-[12px] text-secondary">
                Governed local-first Rust capabilities available with 0 MCP servers.
              </p>
            </div>
            {builtinTools && (
              <Switch
                checked={enabled}
                disabled={savingBuiltins}
                onChange={(next) => void handleToggleBuiltinTools(next)}
                label={enabled ? "Enabled in General Chat" : "Disabled in General Chat"}
              />
            )}
          </div>

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {generalTools.map((tool) => {
              const Icon = localToolIcon(tool.icon);
              return (
                <div
                  key={tool.id}
                  className="flex flex-col justify-between rounded-xl border border-border-subtle bg-surface p-4"
                >
                  <div className="flex items-start gap-3">
                    <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-mint">
                      <Icon className="h-4 w-4" strokeWidth={1.75} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-sm font-medium text-primary">
                          {tool.label}
                        </span>
                        <StatusPill
                          tone={enabled ? "mint" : "neutral"}
                          dot
                          label={enabled ? "Built-in" : "Off"}
                        />
                      </div>
                      <p className="mt-1 text-[13px] text-secondary">
                        {tool.description}
                      </p>
                    </div>
                  </div>
                  <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-border-subtle pt-2.5">
                    {tool.policies.map((p) => (
                      <div
                        key={p.label}
                        className="inline-flex items-center gap-1.5 text-[11px] text-secondary"
                      >
                        <span className="text-muted">{p.label}:</span>
                        <PolicyBadge policy={p.policy} />
                      </div>
                    ))}
                  </div>
                </div>
              );
            })}
          </div>

          {groupedBuiltins.length > 0 && (
            <div className="space-y-3">
              {groupedBuiltins.map((group) => (
                <div key={group.label} className="space-y-1.5">
                  <div className="flex items-center justify-between px-1">
                    <h3 className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                      {group.label}
                    </h3>
                    <span className="font-mono text-[11px] text-muted tabular-nums">
                      {group.items.length}
                    </span>
                  </div>
                  <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-surface">
                    {group.items.map((tool) => (
                      <div
                        key={tool.name}
                        className="flex flex-wrap items-center justify-between gap-3 px-4 py-2.5"
                      >
                        <div className="min-w-0 flex-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="font-mono text-xs font-medium text-primary">
                              {tool.name}
                            </span>
                            <PolicyBadge policy={toActionPolicy(tool.permission)} />
                            {group.label === "Coding" ? (
                              <span className="text-[11px] text-secondary">
                                {tool.permission === "deny"
                                  ? "Denied"
                                  : enabled && builtinTools?.enableCodingTools
                                    ? "Active (Ask)"
                                    : "Opt-in · Approval required"}
                              </span>
                            ) : tool.mutating && (
                              <span className="text-[11px] text-amber">Mutating</span>
                            )}
                          </div>
                          <p className="mt-0.5 text-[12px] text-secondary">
                            {tool.description}
                          </p>
                        </div>
                        <Select
                          ariaLabel={`Policy for ${tool.name}`}
                          size="sm"
                          align="right"
                          className="w-28"
                          disabled={savingBuiltins}
                          value={tool.permission}
                          onChange={(val) =>
                            void handleSetBuiltinToolPolicy(tool.name, val as ToolPermission)
                          }
                          options={[
                            ...(group.label === "Coding" ? [] : [
                              { value: "allow", label: "Allow", dot: "mint" } as const,
                            ]),
                            { value: "ask", label: "Ask", dot: "amber" },
                            { value: "deny", label: "Deny", dot: "danger" },
                          ]}
                        />
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          )}
        </section>
      )}

      {externalTools.length > 0 && (
        <section className="space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              EXTERNAL-AGENT &amp; FUTURE TOOLS
            </h2>
            <span className="text-[11px] text-muted">
              Not exposed in General Chat
            </span>
          </div>

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {externalTools.map((tool) => {
              const Icon = localToolIcon(tool.icon);
              return (
                <div
                  key={tool.id}
                  className="flex flex-col justify-between rounded-xl border border-border-subtle bg-surface p-4"
                >
                  <div className="flex items-start gap-3">
                    <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-secondary">
                      <Icon className="h-4 w-4" strokeWidth={1.75} />
                    </div>
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-sm font-medium text-primary">
                          {tool.label}
                        </span>
                        <StatusPill tone="neutral" label="External agents" />
                      </div>
                      <p className="mt-1 text-[13px] text-secondary">
                        {tool.description}
                      </p>
                    </div>
                  </div>

                  <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-border-subtle pt-2.5">
                    {tool.policies.map((p) => (
                      <div
                        key={p.label}
                        className="inline-flex items-center gap-1.5 text-[11px] text-secondary"
                      >
                        <span className="text-muted">{p.label}:</span>
                        <PolicyBadge policy={p.policy} />
                      </div>
                    ))}
                  </div>
                </div>
              );
            })}
          </div>
        </section>
      )}
    </div>
  );
}
