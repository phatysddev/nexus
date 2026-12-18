import { PolicyBadge, StatusPill } from "../../../components/ui";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { localToolIcon } from "./pluginIcons";

export function LocalTools({ model }: { model: PluginsConnectionsModel }) {
  const { filteredLocalTools } = model;
  return (
    <section className="space-y-3">
      <div className="flex items-center justify-between">
        <h2 className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          LOCAL TOOLS
        </h2>
        <span className="text-[11px] text-muted">
          Built-in Rust host capabilities
        </span>
      </div>

      <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
        {filteredLocalTools.map((tool) => {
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
                    <StatusPill tone="mint" dot label="Built-in" />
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
  );
}
