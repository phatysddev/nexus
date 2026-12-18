import { ShieldCheck } from "lucide-react";
import { Button, Card, PolicyBadge, StatusPill } from "../../components/ui";
import { EmergencyStopCard } from "./components/EmergencyStopCard";
import { usePrivacySettings } from "./hooks/usePrivacySettings";

const ACTION_CATEGORIES: Array<{
  key: string;
  label: string;
  hint: string;
}> = [
  {
    key: "local_file_read",
    label: "Local File Read",
    hint: "Read files inside registered project workspaces.",
  },
  {
    key: "local_file_write",
    label: "Local File Write",
    hint: "Modify or create files in local directories.",
  },
  {
    key: "terminal_shell",
    label: "Terminal / Shell",
    hint: "Execute local CLI commands, tests, or linters.",
  },
  {
    key: "git_operations",
    label: "Git Operations",
    hint: "Create worktrees, commit, or interact with remotes.",
  },
  {
    key: "external_cloud_read",
    label: "External Cloud Read",
    hint: "Query Gmail receipts or read-only MCP resources.",
  },
  {
    key: "external_cloud_write",
    label: "External Cloud Write",
    hint: "Append Google Sheets rows or send outbound actions.",
  },
];

const AUTONOMY_MODES = [
  ["manual", "Manual", "Require approval for every tool & external write."],
  ["adaptive", "Adaptive", "Allowed reads run; writes pause for approval."],
  ["autonomous", "Autonomous", "Auto-run scoped policies up to run caps."],
] as const;

export function PrivacyPermissionsView() {
  const {
    settings,
    saving,
    confirmStop,
    setConfirmStop,
    stopping,
    stopReport,
    banner,
    error,
    setAutonomyLevel,
    setActionPolicy,
    updateLimits,
    updateBudgetCap,
    saveCurrent,
    handleEmergencyStop,
  } = usePrivacySettings();

  return (
    <div className="space-y-5">
      {error && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
          {error}
        </div>
      )}
      {banner && (
        <div className="rounded-xl border border-mint/30 bg-mint-bg px-4 py-3 text-xs text-mint">
          {banner}
        </div>
      )}

      <Card variant="form">
        <div className="flex items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-medium text-primary">
              Global Autonomy Level
            </h2>
            <p className="mt-0.5 text-xs text-secondary">
              Default governance mode applied across Native and External agents.
            </p>
          </div>
          <StatusPill tone="mint" label={settings.governance.autonomyLevel} />
        </div>

        <div className="grid grid-cols-1 gap-2 rounded-lg border border-border-subtle bg-canvas p-1 sm:grid-cols-3">
          {AUTONOMY_MODES.map(([id, label, hint]) => {
            const active = settings.governance.autonomyLevel === id;
            return (
              <button
                key={id}
                type="button"
                disabled={saving}
                onClick={() => setAutonomyLevel(id)}
                className={`rounded-md px-3 py-2 text-left transition-colors ${
                  active
                    ? "bg-mint-bg text-mint"
                    : "text-secondary hover:bg-surface-elevated hover:text-primary"
                }`}
              >
                <div className="text-xs font-semibold">{label}</div>
                <div className="mt-0.5 text-[11px] opacity-80">{hint}</div>
              </button>
            );
          })}
        </div>
      </Card>

      <Card variant="form">
        <div className="flex items-center gap-2">
          <ShieldCheck className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <h2 className="text-sm font-medium text-primary">
            Action Permissions Matrix
          </h2>
        </div>

        <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
          {ACTION_CATEGORIES.map((cat) => {
            const policy = settings.governance.actionMatrix[cat.key] ?? "ask";
            return (
              <div
                key={cat.key}
                className="flex flex-wrap items-center justify-between gap-3 px-4 py-3"
              >
                <div>
                  <div className="text-xs font-medium text-primary">
                    {cat.label}
                  </div>
                  <div className="text-[11px] text-muted">{cat.hint}</div>
                </div>
                <div className="flex items-center gap-2">
                  <PolicyBadge policy={policy} />
                  <select
                    value={policy}
                    disabled={saving}
                    onChange={(e) =>
                      setActionPolicy(
                        cat.key,
                        e.target.value as "allow" | "ask" | "deny",
                      )
                    }
                    className="rounded-lg border border-border-subtle bg-surface px-2.5 py-1 text-xs text-primary focus:border-border-strong focus:outline-none"
                  >
                    <option value="allow">Allowed</option>
                    <option value="ask">Ask</option>
                    <option value="deny">Denied</option>
                  </select>
                </div>
              </div>
            );
          })}
        </div>
      </Card>

      <Card variant="form">
        <div className="flex items-center justify-between gap-2">
          <div>
            <h2 className="text-sm font-medium text-primary">
              Execution Limits &amp; Monthly Budget Caps
            </h2>
            <p className="mt-0.5 text-xs text-secondary">
              Per-run safety ceilings and monthly USD caps enforced by Budget Guard.
            </p>
          </div>
          <Button variant="primarySmall" disabled={saving} onClick={saveCurrent}>
            {saving ? "Saving…" : "Save limits"}
          </Button>
        </div>

        <div className="grid grid-cols-2 gap-3 sm:grid-cols-4">
          <div>
            <label className="block text-[11px] text-muted">
              Max Tool Calls / Run
            </label>
            <input
              type="number"
              min={1}
              max={100}
              value={settings.governance.maxToolCalls}
              onChange={(e) =>
                updateLimits({ maxToolCalls: Number(e.target.value) || 12 })
              }
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
          <div>
            <label className="block text-[11px] text-muted">
              Max Duration (mins)
            </label>
            <input
              type="number"
              min={1}
              max={240}
              value={settings.governance.maxDurationMins}
              onChange={(e) =>
                updateLimits({ maxDurationMins: Number(e.target.value) || 30 })
              }
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
          <div>
            <label className="block text-[11px] text-muted">
              OpenAI Cap ($/mo)
            </label>
            <input
              type="number"
              min={1}
              step={1}
              value={settings.budget.monthlyUsd.openai ?? 40}
              onChange={(e) =>
                updateBudgetCap("openai", Number(e.target.value) || 40)
              }
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
          <div>
            <label className="block text-[11px] text-muted">
              Gemini Cap ($/mo)
            </label>
            <input
              type="number"
              min={1}
              step={1}
              value={settings.budget.monthlyUsd.gemini ?? 10}
              onChange={(e) =>
                updateBudgetCap("gemini", Number(e.target.value) || 10)
              }
              className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </div>
        </div>
      </Card>

      <EmergencyStopCard
        confirmStop={confirmStop}
        onConfirmChange={setConfirmStop}
        stopping={stopping}
        stopReport={stopReport}
        onTriggerStop={() => void handleEmergencyStop()}
      />
    </div>
  );
}
