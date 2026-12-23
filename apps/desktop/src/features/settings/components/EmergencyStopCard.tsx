import { AlertTriangle, OctagonX } from "lucide-react";
import { Button } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import type { EmergencyStopReport } from "../../../types";
import { SettingsGroup, SettingsRow } from "./SettingsPrimitives";

interface EmergencyStopCardProps {
  confirmStop: boolean;
  onConfirmChange: (confirm: boolean) => void;
  stopping: boolean;
  stopReport: EmergencyStopReport | null;
  onTriggerStop: () => void;
}

export function EmergencyStopCard({
  confirmStop,
  onConfirmChange,
  stopping,
  stopReport,
  onTriggerStop,
}: EmergencyStopCardProps) {
  return (
    <SettingsGroup title="Emergency stop" danger className="mt-8">
      <SettingsRow
        label={
          <span className="inline-flex items-center gap-1.5 text-danger">
            <OctagonX className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Stop all executions</span>
          </span>
        }
        description="Immediately cancels running agent loops, terminates external CLI child processes, and marks interrupted runs as cancelled."
        control={
          !confirmStop ? (
            <button
              type="button"
              onClick={() => onConfirmChange(true)}
              className="inline-flex items-center gap-1.5 rounded-lg bg-danger px-3.5 py-2 text-xs font-semibold text-danger-text transition-opacity hover:opacity-90"
            >
              <AlertTriangle className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Stop all executions</span>
            </button>
          ) : (
            <div className="flex items-center gap-2">
              <Button variant="secondary" onClick={() => onConfirmChange(false)}>
                Cancel
              </Button>
              <button
                type="button"
                disabled={stopping}
                onClick={onTriggerStop}
                className="inline-flex items-center gap-1.5 rounded-lg bg-danger px-3.5 py-2 text-xs font-semibold text-danger-text transition-opacity hover:opacity-90 disabled:opacity-50"
              >
                <OctagonX className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>{stopping ? "Stopping…" : "Confirm stop all"}</span>
              </button>
            </div>
          )
        }
      >
        {stopReport && (
          <p
            role="status"
            className="mt-2 font-mono text-[11px] text-danger"
          >
            {collapseEmbeddedHomePaths(stopReport.message)}
          </p>
        )}
      </SettingsRow>
    </SettingsGroup>
  );
}
