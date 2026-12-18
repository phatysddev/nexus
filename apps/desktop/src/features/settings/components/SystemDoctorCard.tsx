import { ExternalLink, RefreshCw, Stethoscope } from "lucide-react";
import { Button, Card, StatusPill } from "../../../components/ui";
import type { DiagnosticStatus, DoctorReport } from "../../../types";

interface SystemDoctorCardProps {
  report: DoctorReport | null;
  running: boolean;
  onRunDiagnostics: () => void;
  onOpenOsSettings: (target: string) => void;
}

function statusPillProps(status: DiagnosticStatus): {
  tone: "mint" | "amber" | "danger";
  label: string;
} {
  switch (status) {
    case "pass":
      return { tone: "mint", label: "Pass" };
    case "warn":
      return { tone: "amber", label: "Warn" };
    case "fail":
      return { tone: "danger", label: "Fail" };
  }
}

export function SystemDoctorCard({
  report,
  running,
  onRunDiagnostics,
  onOpenOsSettings,
}: SystemDoctorCardProps) {
  return (
    <Card variant="form">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Stethoscope className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">System Doctor</h2>
            <p className="text-[11px] text-muted">
              Cross-platform storage, config, security, database, and OS readiness checks.
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          {report && (
            <div className="flex items-center gap-1.5 text-[11px]">
              <StatusPill tone="mint" label={`${report.passed} pass`} dot={false} />
              {report.warned > 0 && (
                <StatusPill tone="amber" label={`${report.warned} warn`} dot={false} />
              )}
              {report.failed > 0 && (
                <StatusPill tone="danger" label={`${report.failed} fail`} dot={false} />
              )}
            </div>
          )}
          <Button variant="compact" disabled={running} onClick={onRunDiagnostics}>
            <RefreshCw className="h-3 w-3" strokeWidth={1.75} />
            <span>{running ? "Running…" : "Run diagnostics"}</span>
          </Button>
        </div>
      </div>

      <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
        {!report ? (
          <div className="px-4 py-3 text-xs text-muted">
            Run diagnostics to inspect config, auth permissions, sqlite-vec, Git, Ollama, and OS readiness.
          </div>
        ) : (
          report.checks.map((check) => {
            const pill = statusPillProps(check.status);
            return (
              <div key={check.id} className="space-y-1.5 px-4 py-3 text-xs">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-medium text-primary">{check.label}</span>
                      <span className="rounded bg-surface px-1.5 py-0.5 font-mono text-[10px] text-muted">
                        {check.category}
                      </span>
                    </div>
                    <div className="mt-0.5 text-[11px] text-secondary">
                      {check.detail}
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    <StatusPill tone={pill.tone} label={pill.label} />
                    {check.osSettingsTarget && (
                      <Button
                        variant="compact"
                        onClick={() => onOpenOsSettings(check.osSettingsTarget!)}
                      >
                        <span>Open OS Settings</span>
                        <ExternalLink className="h-3 w-3" strokeWidth={1.75} />
                      </Button>
                    )}
                  </div>
                </div>

                {check.remediationHint && (
                  <div
                    className={`rounded-lg border px-2.5 py-1.5 text-[11px] ${
                      check.status === "fail"
                        ? "border-danger/30 bg-danger-bg text-danger"
                        : "border-amber/25 bg-amber-bg/40 text-amber"
                    }`}
                  >
                    {check.remediationHint}
                  </div>
                )}
              </div>
            );
          })
        )}
      </div>
    </Card>
  );
}
