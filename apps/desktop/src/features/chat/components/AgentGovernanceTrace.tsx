import { useId, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { UiMessage } from "../chat";
import { TraceItems, TraceRow, traceLinkClass } from "./AgentTraceRow";

const outcomes: Record<string, { label: string; color: string }> = {
  ok: { label: "Allowed", color: "text-mint" },
  allow: { label: "Allowed", color: "text-mint" },
  allowed: { label: "Allowed", color: "text-mint" },
  deny: { label: "Denied", color: "text-danger" },
  denied: { label: "Denied", color: "text-danger" },
  executed: { label: "Done", color: "text-mint" },
  approved_once: { label: "Approved once", color: "text-mint" },
  approved_scoped: { label: "Scoped", color: "text-mint" },
  awaiting_approval: { label: "Awaiting approval", color: "text-amber" },
  pending: { label: "Awaiting approval", color: "text-amber" },
  approval_required: { label: "Awaiting approval", color: "text-amber" },
  failed: { label: "Failed", color: "text-danger" },
  error: { label: "Failed", color: "text-danger" },
  emergency_stopped: { label: "Emergency stop", color: "text-danger" },
};

export function AgentGovernanceTrace({ message }: { message: UiMessage }) {
  const id = useId();
  const [expanded, setExpanded] = useState<string>();
  const traces = message.toolCalls ?? [];
  const approvals = (message.pendingApprovals ?? []).filter((approval) =>
    !traces.some((trace) => trace.status === "approval_required" && approval.status === "pending" &&
      trace.summary?.endsWith(`Approval #${approval.id}`)),
  );
  const rows = [
    ...traces.map((trace, index) => ({ ...trace, id: `trace-${index}` })),
    ...approvals.map((approval) => ({
      id: `approval-${approval.id}`,
      toolName: approval.toolName,
      serverId: approval.serverId,
      status: approval.status,
      summary: [approval.actionLabel, approval.executionError].filter(Boolean).join(" · "),
      sourceCount: null,
    })),
  ];
  if (!rows.length) return null;
  const current = rows.find((row) => row.id === expanded);

  return (
    <TraceRow label="Tools">
      <TraceItems>
        {rows.map((row) => {
          const name = redactSecrets(row.toolName || row.serverId);
          const outcome = Object.prototype.hasOwnProperty.call(outcomes, row.status) ? outcomes[row.status] : undefined;
          const status = outcome?.label || redactSecrets(row.status.replace(/_/g, " "));
          const disclose = row.summary || (row.toolName && row.serverId) || Number.isFinite(row.sourceCount);
          return (
            <span key={row.id}>
              {disclose ? (
                <button
                  type="button"
                  aria-expanded={expanded === row.id}
                  aria-controls={id}
                  title={row.serverId ? redactSecrets(`${row.serverId} · ${row.toolName}`) : undefined}
                  className={`font-mono text-left wrap-anywhere text-secondary tabular-nums ${traceLinkClass}`}
                  onClick={() => setExpanded(expanded === row.id ? undefined : row.id)}
                >
                  {name}
                </button>
              ) : <span className="font-mono text-secondary tabular-nums">{name}</span>}
              {status && <> <span className={outcome?.color}>{status}</span></>}
            </span>
          );
        })}
      </TraceItems>
      <p id={id} hidden={!current} className="mt-0.5 wrap-anywhere text-secondary">
        {current?.serverId && <span className="font-mono text-muted tabular-nums">{redactSecrets(current.serverId)} · </span>}
        {current?.summary && redactSecrets(current.summary)}
        {typeof current?.sourceCount === "number" && Number.isFinite(current.sourceCount) && (
          <span className="font-mono text-muted tabular-nums">{current.summary && " · "}{current.sourceCount} sources</span>
        )}
      </p>
    </TraceRow>
  );
}
