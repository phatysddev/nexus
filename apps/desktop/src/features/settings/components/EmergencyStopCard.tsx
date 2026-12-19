import { AlertTriangle, OctagonX } from "lucide-react";
import { Button } from "../../../components/ui";
import type { EmergencyStopReport } from "../../../types";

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
    <div className="rounded-xl border border-danger/40 bg-danger-bg p-5">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="space-y-1">
          <div className="flex items-center gap-2 text-sm font-semibold text-danger">
            <OctagonX className="h-4 w-4" strokeWidth={1.75} />
            <span>Emergency Stop</span>
          </div>
          <p className="text-xs leading-relaxed text-secondary">
            Immediately cancels all running agent loops, terminates active
            external CLI child processes, and marks interrupted runs as cancelled.
          </p>
        </div>

        {!confirmStop ? (
          <button
            type="button"
            onClick={() => onConfirmChange(true)}
            className="inline-flex items-center gap-1.5 rounded-lg bg-danger px-4 py-2 text-xs font-semibold text-danger-text transition-opacity hover:opacity-90"
          >
            <AlertTriangle className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Stop all executions</span>
          </button>
        ) : (
          <div className="flex items-center gap-2">
            <Button
              variant="secondary"
              onClick={() => onConfirmChange(false)}
            >
              Cancel
            </Button>
            <button
              type="button"
              disabled={stopping}
              onClick={onTriggerStop}
              className="inline-flex items-center gap-1.5 rounded-lg bg-danger px-4 py-2 text-xs font-semibold text-danger-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <OctagonX className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{stopping ? "Stopping…" : "Confirm Stop All"}</span>
            </button>
          </div>
        )}
      </div>

      {stopReport && (
        <div className="mt-3 rounded-lg border border-danger/30 bg-canvas px-3 py-2 font-mono text-[11px] text-primary">
          {stopReport.message}
        </div>
      )}
    </div>
  );
}
