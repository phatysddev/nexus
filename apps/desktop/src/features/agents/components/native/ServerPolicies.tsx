import { PolicyBadge, StatusPill, ToggleSwitch } from "../../../../components/ui";
import { type NativeAgentWizardModel } from "../../hooks/useNativeAgentWizard";

export function ServerPolicies({ model }: { model: NativeAgentWizardModel }) {
  const {
    availableServers, selectedMcpServers, toolPermissions,
    toggleServer, setToolPolicy,
  } = model;
  return (
    <div className="space-y-3">
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
        Connected MCP Servers &amp; Per-Tool Permissions
      </div>

      {availableServers.map((srv) => {
        const checked = selectedMcpServers.includes(srv.id);
        const toolNames = Object.keys(srv.permissions);
        return (
          <div
            key={srv.id}
            className="rounded-xl border border-border-subtle bg-canvas p-3.5"
          >
            <div className="flex items-center justify-between gap-3">
              <div>
                <div className="flex items-center gap-2">
                  <span className="text-[13px] font-medium text-primary">
                    {srv.label}
                  </span>
                  <StatusPill
                    tone={
                      srv.status === "connected" ? "mint" : "amber"
                    }
                    dot
                    label={srv.status}
                  />
                </div>
                <p className="mt-0.5 text-xs text-secondary">
                  {srv.description}
                </p>
              </div>
              <ToggleSwitch
                checked={checked}
                onChange={() => toggleServer(srv.id)}
              />
            </div>

            {checked && toolNames.length > 0 && (
              <div className="mt-3 divide-y divide-border-subtle rounded-lg border border-border-subtle bg-surface">
                {toolNames.map((tName) => {
                  const key = `${srv.id}:${tName}`;
                  const perm =
                    toolPermissions[key] ??
                    srv.permissions[tName] ??
                    "ask";
                  return (
                    <div
                      key={key}
                      className="flex flex-wrap items-center justify-between gap-2 px-3 py-2"
                    >
                      <div className="flex items-center gap-2">
                        <span className="font-mono text-xs text-primary">
                          {tName}
                        </span>
                        <PolicyBadge
                          policy={perm}
                        />
                      </div>

                      <div className="inline-flex rounded-md border border-border-subtle bg-canvas p-0.5">
                        {(["allow", "ask", "deny"] as const).map(
                          (opt) => (
                            <button
                              key={opt}
                              type="button"
                              onClick={() => setToolPolicy(key, opt)}
                              className={`rounded px-2 py-0.5 text-[11px] font-medium capitalize ${
                                perm === opt
                                  ? opt === "allow"
                                    ? "bg-mint-bg text-mint"
                                    : opt === "ask"
                                      ? "bg-amber-bg text-amber"
                                      : "bg-danger-bg text-danger"
                                  : "text-muted hover:text-primary"
                              }`}
                            >
                              {opt}
                            </button>
                          ),
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        );
      })}
    </div>
  );
}
