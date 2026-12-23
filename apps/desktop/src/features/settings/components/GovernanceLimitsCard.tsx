import { Button } from "../../../components/ui";
import type { PrivacySettings } from "../../../types";
import {
  SettingsGroup,
  SettingsNumberStepper,
  SettingsRow,
} from "./SettingsPrimitives";

export function GovernanceLimitsCard({
  settings,
  saving,
  updateLimits,
  saveCurrent,
}: {
  settings: PrivacySettings;
  saving: boolean;
  updateLimits: (patch: { maxToolCalls?: number; maxDurationMins?: number }) => void;
  saveCurrent: () => void;
}) {
  return (
    <SettingsGroup
      title="Execution limits"
      description="Per-run safety ceilings enforced by NEXUS."
      className="mt-8"
      action={
        <Button variant="secondary" disabled={saving} onClick={saveCurrent}>
          {saving ? "Saving…" : "Save limits"}
        </Button>
      }
    >
      <SettingsRow
        label="Max tool calls per run"
        description="Stop execution if an agent exceeds this tool-call count (1–100)."
        control={
          <SettingsNumberStepper
            ariaLabel="Max tool calls per run"
            min={1}
            max={100}
            step={1}
            disabled={saving}
            value={settings.governance.maxToolCalls}
            onChange={(next) => updateLimits({ maxToolCalls: next })}
          />
        }
      />

      <SettingsRow
        label="Max run duration"
        description="Cooperative deadline applied to governed runs (1–240 mins)."
        control={
          <SettingsNumberStepper
            ariaLabel="Max run duration in minutes"
            min={1}
            max={240}
            step={1}
            suffix="mins"
            disabled={saving}
            value={settings.governance.maxDurationMins}
            onChange={(next) => updateLimits({ maxDurationMins: next })}
          />
        }
      />
    </SettingsGroup>
  );
}
