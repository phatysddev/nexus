import { Select, StatusDot, Switch } from "../../../components/ui";
import { type BuiltinToolInfo, type ToolPermission } from "../../../types";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { type LocalToolItem } from "../plugins";
import { localToolIcon } from "./pluginIcons";
import { SettingsGroup, SettingsRow } from "./SettingsPrimitives";

type LocalGroupKey = "Read" | "Write & Creative" | "Coding (Opt-in)";

function groupForBuiltin(tool: BuiltinToolInfo): LocalGroupKey {
  if (tool.category === "Coding") return "Coding (Opt-in)";
  if (tool.category === "Creative" || tool.mutating) return "Write & Creative";
  return "Read";
}

function groupForFallback(tool: LocalToolItem): LocalGroupKey {
  if (tool.scope === "external_only") return "Coding (Opt-in)";
  if (tool.id === "image-generation" || tool.policies.some((p) => p.policy === "ask")) {
    return "Write & Creative";
  }
  return "Read";
}

function summaryPolicy(tool: LocalToolItem): {
  tone: "mint" | "amber" | "muted";
  label: string;
} {
  if (tool.scope === "external_only") return { tone: "muted", label: "Opt-in" };
  if (tool.policies.some((p) => p.policy === "ask")) return { tone: "amber", label: "Ask" };
  return { tone: "mint", label: "Allowed" };
}

export function LocalTools({ model }: { model: PluginsConnectionsModel }) {
  const {
    filteredLocalTools,
    builtinTools,
    savingBuiltins,
    handleToggleBuiltinTools,
    handleSetBuiltinToolPolicy,
  } = model;

  const enabled = builtinTools?.enableBuiltinTools ?? true;
  const externalTools = filteredLocalTools.filter((t) => t.scope === "external_only");
  const liveBuiltins = builtinTools?.tools ?? [];
  const hasLiveBuiltins = liveBuiltins.length > 0;

  const groups: LocalGroupKey[] = ["Read", "Write & Creative", "Coding (Opt-in)"];

  return (
    <SettingsGroup title="Local tools" className="mt-8">
      {builtinTools && (
        <SettingsRow
          label="Built-in chat tools"
          description="Governed local-first capabilities available without MCP servers."
          control={
            <Switch
              checked={enabled}
              disabled={savingBuiltins}
              label="Built-in chat tools"
              hideLabel
              onChange={(next) => void handleToggleBuiltinTools(next)}
            />
          }
        />
      )}

      {groups.map((group) => {
        const builtinItems = hasLiveBuiltins
          ? liveBuiltins.filter((t) => groupForBuiltin(t) === group)
          : [];
        const fallbackItems = hasLiveBuiltins
          ? group === "Coding (Opt-in)"
            ? externalTools
            : []
          : filteredLocalTools.filter((t) => groupForFallback(t) === group);

        if (builtinItems.length === 0 && fallbackItems.length === 0) return null;

        return (
          <div key={group} className="pt-4 pb-1">
            <div className="mb-1 flex items-center justify-between text-xs text-muted">
              <span>{group}</span>
              <span className="font-mono tabular-nums text-[11px]">
                {builtinItems.length + fallbackItems.length}
              </span>
            </div>

            <div className="divide-y divide-border-subtle">
              {builtinItems.map((tool) => {
                const isCoding = group === "Coding (Opt-in)";
                const askLabel =
                  isCoding && !(enabled && builtinTools?.enableCodingTools)
                    ? "Opt-in"
                    : "Ask";
                return (
                  <div
                    key={tool.name}
                    className="flex items-center justify-between gap-4 py-2.5"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="truncate font-mono text-[12.5px] font-medium text-primary">
                        {tool.name}
                      </div>
                      <p className="mt-0.5 truncate text-xs text-muted">
                        {tool.description}
                      </p>
                    </div>
                    <Select
                      ariaLabel={`Policy for ${tool.name}`}
                      size="sm"
                      align="right"
                      disabled={savingBuiltins}
                      value={tool.permission}
                      onChange={(val) =>
                        void handleSetBuiltinToolPolicy(tool.name, val as ToolPermission)
                      }
                      options={[
                        ...(isCoding
                          ? []
                          : [{ value: "allow", label: "Allowed", dot: "mint" as const }]),
                        { value: "ask", label: askLabel, dot: "amber" as const },
                        { value: "deny", label: "Denied", dot: "danger" as const },
                      ]}
                      className="w-[112px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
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
                    className="flex items-center justify-between gap-4 py-2.5"
                  >
                    <div className="flex min-w-0 flex-1 items-start gap-3">
                      <Icon
                        className="mt-0.5 h-4 w-4 shrink-0 text-muted"
                        strokeWidth={1.75}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="truncate text-[13px] font-medium text-primary">
                          {tool.label}
                        </div>
                        <p className="mt-0.5 truncate text-xs text-muted">
                          {tool.description}
                        </p>
                      </div>
                    </div>
                    <span
                      className={`inline-flex shrink-0 items-center gap-1.5 text-xs ${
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
          </div>
        );
      })}
    </SettingsGroup>
  );
}
