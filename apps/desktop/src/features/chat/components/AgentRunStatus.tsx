import { useEffect, useState } from "react";
import type { ReactNode } from "react";
import { redactSecrets } from "../../../lib/redact";
import "./agentOutput.css";

export interface AgentRunNotice {
  label: string;
  tone: "warning" | "danger";
  detail?: string;
}

function ElapsedTime({ startedAt }: { startedAt: number }) {
  const [now, setNow] = useState(() => performance.now());

  useEffect(() => {
    const timer = window.setInterval(() => setNow(performance.now()), 250);
    return () => window.clearInterval(timer);
  }, [startedAt]);

  return <span className="font-mono tabular-nums">{Math.max(0, (now - startedAt) / 1000).toFixed(1)}s</span>;
}

export function AgentRunProgress({
  label,
  detail,
  startedAt,
}: {
  label: string;
  detail?: string;
  startedAt: number;
}) {
  return (
    <div
      className={`mb-1.5 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-muted ${
        detail ? "font-mono text-[12px]" : "text-[12.5px]"
      }`}
    >
      <span aria-hidden="true" className="agent-routing-pulse size-1.5 shrink-0 rounded-full bg-mint" />
      <span role="status">
        {label}
        {detail ? ` · ${redactSecrets(detail)}…` : null}
      </span>
      <span aria-hidden="true" className="flex items-center gap-2">
        <span>·</span>
        <ElapsedTime startedAt={startedAt} />
      </span>
    </div>
  );
}

export function AgentRunWarning({ notice, action }: { notice: AgentRunNotice; action?: ReactNode }) {
  const tone = notice.tone === "danger" ? "border-danger text-danger" : "border-amber text-amber";
  return (
    <aside className={`mb-2 flex flex-wrap items-start gap-x-3 gap-y-1 border-l-2 pl-3 text-[12.5px] ${tone}`}>
      <div role={notice.tone === "danger" || notice.detail ? "alert" : "status"} className="min-w-0 flex-1 wrap-anywhere">
        <span className="font-medium">{notice.label}</span>
        {notice.detail && <p className="mt-0.5 text-secondary">{redactSecrets(notice.detail)}</p>}
      </div>
      {action}
    </aside>
  );
}
