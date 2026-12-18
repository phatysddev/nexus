import { Card } from "../../../../components/ui";
import { type NativeAgentWizardModel } from "../../hooks/useNativeAgentWizard";
import { ServerPolicies } from "./ServerPolicies";

export function ToolsStep({ model }: { model: NativeAgentWizardModel }) {
  const {
    memories, autonomy, setAutonomy,
    selectedBrain, maxToolCalls, setMaxToolCalls, maxDurationMins,
    setMaxDurationMins, executionBudgetUsd, setExecutionBudgetUsd, toggleBrain,
  } = model;
  return (
    <Card variant="spacious">
      <div>
        <h2 className="text-base font-semibold text-primary">
          3. Tools, Autonomy &amp; Execution Limits
        </h2>
        <p className="mt-0.5 text-xs text-secondary">
          Govern MCP tool access with explicit Allowed, Ask, and
          Denied policies plus per-run safety caps.
        </p>
      </div>

      {/* Autonomy level segmented control */}
      <div>
        <label className="block text-xs font-medium text-secondary">
          Autonomy Level
        </label>
        <div className="mt-1.5 grid grid-cols-3 gap-2 rounded-lg border border-border-subtle bg-canvas p-1">
          {(
            [
              ["manual", "Manual", "Ask before every tool"],
              ["adaptive", "Adaptive", "Allowed runs; Ask writes"],
              ["autonomous", "Autonomous", "Auto-run scoped tools"],
            ] as const
          ).map(([id, title, hint]) => {
            const active = autonomy === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setAutonomy(id)}
                className={`rounded-md px-3 py-2 text-left transition-colors ${
                  active
                    ? "bg-mint-bg text-mint"
                    : "text-secondary hover:bg-surface-elevated hover:text-primary"
                }`}
              >
                <div className="text-xs font-semibold">{title}</div>
                <div className="text-[10px] opacity-80">{hint}</div>
              </button>
            );
          })}
        </div>
      </div>

      {/* Connected MCP Servers + Per-tool permissions */}
      <ServerPolicies model={model} />

      {/* Execution limits */}
      <div className="grid grid-cols-1 gap-3 border-t border-border-subtle pt-4 sm:grid-cols-3">
        <div>
          <label className="block text-xs font-medium text-secondary">
            Max Tool Calls
          </label>
          <input
            type="number"
            min={1}
            max={50}
            value={maxToolCalls}
            onChange={(e) => setMaxToolCalls(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
          />
        </div>
        <div>
          <label className="block text-xs font-medium text-secondary">
            Max Duration (mins)
          </label>
          <input
            type="number"
            min={1}
            max={60}
            value={maxDurationMins}
            onChange={(e) => setMaxDurationMins(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
          />
        </div>
        <div>
          <label className="block text-xs font-medium text-secondary">
            Execution Budget (USD)
          </label>
          <input
            type="number"
            min={0.01}
            step={0.05}
            value={executionBudgetUsd}
            onChange={(e) => setExecutionBudgetUsd(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
          />
        </div>
      </div>

      {/* Personal Brain docs */}
      {memories.length > 0 && (
        <div className="border-t border-border-subtle pt-4">
          <div className="mb-2 text-xs font-medium text-secondary">
            Personal Brain Context
          </div>
          <div className="flex flex-wrap gap-2">
            {memories.map((m) => {
              const active = selectedBrain.includes(m.path);
              return (
                <button
                  key={m.path}
                  type="button"
                  onClick={() => toggleBrain(m.path)}
                  className={`rounded-full border px-3 py-1 font-mono text-[11px] transition-colors ${
                    active
                      ? "border-mint/40 bg-mint-bg text-mint"
                      : "border-border-subtle bg-canvas text-secondary hover:border-border-strong"
                  }`}
                >
                  {m.path}
                </button>
              );
            })}
          </div>
        </div>
      )}
    </Card>
  );
}
