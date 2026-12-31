import { useState } from "react";
import { ChevronDown } from "lucide-react";
import { Select, StatusDot, Switch } from "../../../components/ui";
import { type BuiltinToolInfo, type ToolPermission } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { type LocalToolItem } from "../plugins";
import { localToolDisplayInfo, localToolIcon } from "./pluginIcons";

type LocalGroupKey = "Read" | "Write & Creative" | "Coding (Opt-in)";

const GROUP_ORDER: readonly LocalGroupKey[] = [
  "Read",
  "Write & Creative",
  "Coding (Opt-in)",
];

function groupForBuiltin(tool: BuiltinToolInfo): LocalGroupKey {
  if (tool.category === "Coding") return "Coding (Opt-in)";
  if (tool.category === "Creative" || tool.mutating) return "Write & Creative";
  return "Read";
}

function groupForFallback(tool: LocalToolItem): LocalGroupKey {
  if (tool.scope === "external_only") return "Coding (Opt-in)";
  if (
    tool.id === "image-generation" ||
    tool.policies.some((p) => p.policy === "ask")
  ) {
    return "Write & Creative";
  }
  return "Read";
}

function summaryPolicy(tool: LocalToolItem): {
  tone: "mint" | "amber" | "muted";
  label: string;
} {
  if (tool.scope === "external_only") return { tone: "muted", label: "Opt-in" };
  if (tool.policies.some((p) => p.policy === "ask")) {
    return { tone: "amber", label: "Ask" };
  }
  return { tone: "mint", label: "Allowed" };
}

export function LocalTools({ model }: { model: PluginsConnectionsModel }) {
  const {
    builtinTools,
    builtinsEnabled,
    hasLiveBuiltins,
    filteredBuiltinTools,
    filteredLocalTools,
    filteredExternalTools,
    savingBuiltins,
    handleToggleBuiltinTools,
    handleSetBuiltinToolPolicy,
  } = model;

  const [collapsedGroups, setCollapsedGroups] = useState<
    Partial<Record<LocalGroupKey, boolean>>
  >({});

  function toggleGroup(group: LocalGroupKey) {
    setCollapsedGroups((prev) => ({ ...prev, [group]: !prev[group] }));
  }

  return (
    <div>
      <div className="mb-6 flex items-center justify-between gap-4 border-b border-border-subtle pb-4">
        <div className="min-w-0">
          <div className="text-[14px] font-medium text-primary">
            Built-in chat tools
          </div>
          <p className="mt-0.5 text-[12.5px] text-muted">
            Governed local-first capabilities available without MCP servers
          </p>
        </div>
        <Switch
          checked={builtinsEnabled}
          label="Built-in chat tools"
          hideLabel
          onChange={(next) => handleToggleBuiltinTools(next)}
        />
      </div>

      <div className="space-y-6">
        {GROUP_ORDER.map((group) => {
          const builtinItems = hasLiveBuiltins
            ? filteredBuiltinTools.filter((t) => groupForBuiltin(t) === group)
            : [];
          const fallbackItems = hasLiveBuiltins
            ? group === "Coding (Opt-in)"
              ? filteredExternalTools
              : []
            : filteredLocalTools.filter((t) => groupForFallback(t) === group);

          const count = builtinItems.length + fallbackItems.length;
          if (count === 0) return null;

          const collapsed = Boolean(collapsedGroups[group]);

          return (
            <section key={group} aria-label={group}>
              <button
                type="button"
                aria-expanded={!collapsed}
                onClick={() => toggleGroup(group)}
                className="mb-2.5 flex w-full items-center justify-between border-b border-border-subtle/70 pb-2 text-left transition-colors hover:text-primary focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2"
              >
                <span className="inline-flex items-center gap-1.5 text-xs font-medium text-muted">
                  <ChevronDown
                    className={`h-3.5 w-3.5 transition-transform ${
                      collapsed ? "-rotate-90" : ""
                    }`}
                    strokeWidth={1.75}
                  />
                  <span>{group}</span>
                  <span aria-hidden="true" className="text-border-strong">
                    ·
                  </span>
                  <span className="font-mono text-[11px] tabular-nums">
                    {count}
                  </span>
                </span>
              </button>

              {!collapsed && (
                <div
                  className={`grid grid-cols-1 gap-x-6 gap-y-1.5 md:grid-cols-2 ${
                    !builtinsEnabled && group !== "Coding (Opt-in)"
                      ? "opacity-60"
                      : ""
                  }`}
                >
                  {builtinItems.map((tool) => {
                    const isCoding = group === "Coding (Opt-in)";
                    const askLabel =
                      isCoding &&
                      !(builtinsEnabled && builtinTools?.enableCodingTools)
                        ? "Opt-in"
                        : "Ask";
                    const { title, Icon } = localToolDisplayInfo(
                      tool.name,
                      tool.label,
                    );
                    const isOptIn =
                      isCoding &&
                      askLabel === "Opt-in" &&
                      tool.permission === "ask";

                    return (
                      <div
                        key={tool.name}
                        className="flex items-center gap-3 rounded-xl border border-transparent px-2.5 py-2.5 transition-colors hover:border-border-subtle hover:bg-surface"
                      >
                        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-surface-recessed text-secondary">
                          <Icon className="h-4 w-4" strokeWidth={1.75} />
                        </div>

                        <div className="min-w-0 flex-1">
                          <div
                            title={tool.name}
                            className="truncate text-[13.5px] font-medium text-primary"
                          >
                            {title}
                          </div>
                          <p
                            title={tool.description}
                            className="mt-0.5 truncate text-[12px] text-muted"
                          >
                            {tool.description}
                          </p>
                        </div>

                        <Select
                          ariaLabel={`Policy for ${title} (${tool.name})`}
                          size="sm"
                          align="right"
                          disabled={savingBuiltins}
                          value={tool.permission}
                          onChange={(val) =>
                            void handleSetBuiltinToolPolicy(
                              tool.name,
                              val as ToolPermission,
                            )
                          }
                          options={[
                            ...(isCoding
                              ? []
                              : [
                                  {
                                    value: "allow",
                                    label: "Allowed",
                                    dot: "mint" as const,
                                  },
                                ]),
                            {
                              value: "ask",
                              label: askLabel,
                              dot: isOptIn
                                ? ("muted" as const)
                                : ("amber" as const),
                            },
                            {
                              value: "deny",
                              label: "Denied",
                              dot: "danger" as const,
                            },
                          ]}
                          className="w-[104px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface-elevated/60"
                        />
                      </div>
                    );
                  })}

                  {fallbackItems.map((tool) => {
                    const Icon = localToolIcon(tool.icon);
                    const pol = summaryPolicy(tool);

                    return (
                      <div
                        key={tool.id}
                        className="flex items-center gap-3 rounded-xl border border-transparent px-2.5 py-2.5 transition-colors hover:border-border-subtle hover:bg-surface"
                      >
                        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-border-subtle bg-surface-recessed text-secondary">
                          <Icon className="h-4 w-4" strokeWidth={1.75} />
                        </div>

                        <div className="min-w-0 flex-1">
                          <div
                            title={tool.id}
                            className="truncate text-[13.5px] font-medium text-primary"
                          >
                            {tool.label}
                          </div>
                          <p
                            title={tool.description}
                            className="mt-0.5 truncate text-[12px] text-muted"
                          >
                            {tool.description}
                          </p>
                        </div>

                        <span
                          className={`inline-flex w-[76px] shrink-0 items-center justify-end gap-1.5 pr-1 text-xs ${
                            pol.tone === "mint"
                              ? "text-mint"
                              : pol.tone === "amber"
                                ? "text-amber"
                                : "text-muted"
                          }`}
                        >
                          <StatusDot tone={pol.tone} />
                          <span>{pol.label}</span>
                        </span>
                      </div>
                    );
                  })}
                </div>
              )}
            </section>
          );
        })}
      </div>
    </div>
  );
}
