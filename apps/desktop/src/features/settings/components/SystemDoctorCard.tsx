import { useState } from "react";
import { ChevronRight, ExternalLink, RefreshCw } from "lucide-react";
import { StatusDot } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import type { DiagnosticStatus, DoctorReport } from "../../../types";
import { SettingsGroup } from "./SettingsPrimitives";

interface SystemDoctorCardProps {
  report: DoctorReport | null;
  running: boolean;
  onRunDiagnostics: () => void;
  onOpenOsSettings: (target: string) => void;
}

function statusMeta(status: DiagnosticStatus): {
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
  const [expanded, setExpanded] = useState(false);

  const summaryText = report
    ? `${report.passed} pass${report.warned > 0 ? ` · ${report.warned} warn` : ""}${report.failed > 0 ? ` · ${report.failed} fail` : ""}`
    : "Storage, config, security, database, and OS readiness checks";

  return (
    <SettingsGroup title="System doctor" className="mt-8">
      <div className="flex flex-wrap items-center justify-between gap-3 py-3.5">
        <button
          type="button"
          aria-expanded={expanded}
          onClick={() => setExpanded((open) => !open)}
          className="group flex min-w-0 flex-1 items-center justify-between gap-3 text-left"
        >
          <div className="min-w-0">
            <div className="text-[13.5px] font-medium text-primary">
              Diagnostics
            </div>
            <div className="mt-0.5 truncate font-mono text-xs tabular-nums text-muted">
              {summaryText}
            </div>
          </div>
          <span className="flex shrink-0 items-center gap-1 text-xs text-muted transition-colors group-hover:text-secondary">
            <span>{expanded ? "Hide" : "Details"}</span>
            <ChevronRight
              className={`h-3.5 w-3.5 transition-transform ${expanded ? "rotate-90" : ""}`}
              strokeWidth={1.75}
            />
          </span>
        </button>

        <button
          type="button"
          disabled={running}
          onClick={() => {
            setExpanded(true);
            onRunDiagnostics();
          }}
          className="inline-flex shrink-0 items-center gap-1 rounded-md px-2 py-1 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:opacity-45"
        >
          <RefreshCw
            className={`h-3 w-3 ${running ? "animate-spin" : ""}`}
            strokeWidth={1.75}
          />
          <span>{running ? "Running…" : "Run"}</span>
        </button>
      </div>

      {expanded && (
        <div className="divide-y divide-border-subtle border-t border-border-subtle/60 pl-3">
          {!report ? (
            <div className="py-3 text-xs text-muted">
              Run diagnostics to inspect config, permissions, SQLite, Git, Ollama, and OS readiness.
            </div>
          ) : (
            report.checks.map((check) => {
              const st = statusMeta(check.status);
              return (
                <div key={check.id} className="py-3 text-xs">
                  <div className="flex flex-wrap items-start justify-between gap-2">
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="font-medium text-primary">
                          {check.label}
                        </span>
                        <span className="font-mono text-[10.5px] text-muted">
                          {check.category}
                        </span>
                      </div>
                      <div className="mt-0.5 text-[11.5px] text-secondary">
                        {collapseEmbeddedHomePaths(check.detail)}
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-2">
                      <span
                        className={`inline-flex items-center gap-1.5 text-xs ${
                          st.tone === "mint"
                            ? "text-mint"
                            : st.tone === "amber"
                              ? "text-amber"
                              : "text-danger"
                        }`}
                      >
                        <StatusDot tone={st.tone} />
                        <span>{st.label}</span>
                      </span>
                      {check.osSettingsTarget && (
                        <button
                          type="button"
                          onClick={() => onOpenOsSettings(check.osSettingsTarget!)}
                          className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
                        >
                          <span>OS Settings</span>
                          <ExternalLink className="h-3 w-3" strokeWidth={1.75} />
                        </button>
                      )}
                    </div>
                  </div>

                  {check.remediationHint && (
                    <p
                      className={`mt-1 text-[11px] ${
                        check.status === "fail" ? "text-danger" : "text-amber"
                      }`}
                    >
                      {collapseEmbeddedHomePaths(check.remediationHint)}
                    </p>
                  )}
                </div>
              );
            })
          )}
        </div>
      )}
    </SettingsGroup>
  );
}
