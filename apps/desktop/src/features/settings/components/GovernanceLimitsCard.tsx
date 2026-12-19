import { Button, Card } from "../../../components/ui";
import type { PrivacySettings } from "../../../types";

export function GovernanceLimitsCard({
  settings,
  saving,
  updateLimits,
  updateBudgetCap,
  saveCurrent,
}: {
  settings: PrivacySettings;
  saving: boolean;
  updateLimits: (patch: { maxToolCalls?: number; maxDurationMins?: number }) => void;
  updateBudgetCap: (provider: "openai" | "gemini", capUsd: number) => void;
  saveCurrent: () => void;
}) {
  return (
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
          <label className="block text-[11px] text-muted">Max Tool Calls / Run</label>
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
          <label className="block text-[11px] text-muted">Max Duration (mins)</label>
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
          <label className="block text-[11px] text-muted">OpenAI Cap ($/mo)</label>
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
          <label className="block text-[11px] text-muted">Gemini Cap ($/mo)</label>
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
  );
}
