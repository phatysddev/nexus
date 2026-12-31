import { useEffect, useState } from "react";
import { Check, ChevronRight, X } from "lucide-react";
import type { ChatActivityStepEvent } from "../../../types";

type Step = ChatActivityStepEvent & { startedAt?: number };
const seconds = (ms: number) => `${(ms / 1000).toFixed(1)}s`;

function Timer({ step }: { step: Step }) {
  const [now, setNow] = useState(() => performance.now());
  useEffect(() => {
    if (step.status !== "running") return;
    const timer = window.setInterval(() => setNow(performance.now()), 100);
    return () => clearInterval(timer);
  }, [step.status]);
  return <span className="shrink-0 font-mono text-[11px] tabular-nums">
    {seconds(step.durationMs ?? Math.max(0, now - (step.startedAt ?? now)))}
  </span>;
}

export function ChatActivityTimeline({ steps, live, pending, totalMs, hasArtifact }: {
  steps?: Step[];
  live: boolean;
  pending: boolean;
  hasArtifact: boolean;
  totalMs?: number;
}) {
  const [expanded, setExpanded] = useState(false);
  if (!steps?.length) return null;
  const failed = hasArtifact ? 0 : steps.filter(step => step.status === "error").length;
  const waiting = pending && steps.some(step => step.status === "waiting_approval");
  const duration = totalMs ?? steps.reduce((sum, step) => sum + (step.durationMs ?? 0), 0);
  return <div className="mb-2 text-[12.5px] text-muted">
    {!live && <button type="button" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}
      className="inline-flex items-center gap-1.5 rounded-sm hover:text-secondary focus-visible:outline-mint">
      {waiting && <span className="size-1.5 rounded-full bg-amber" />}
      Worked for {seconds(duration)} · {steps.length} {steps.length === 1 ? "step" : "steps"}
      {failed > 0 && <span className="text-danger">({failed} failed)</span>}
      <ChevronRight size={13} strokeWidth={1.75} className={expanded ? "rotate-90" : ""} />
    </button>}
    {(live || expanded) && <ol className="relative ml-1.5 border-l border-border-subtle">
      {steps.map(step => <li key={step.stepId} className="flex min-w-0 flex-wrap items-center gap-x-2 py-0.5">
        <span className="-ml-[7px] grid size-[13px] shrink-0 place-items-center bg-canvas">
          {step.status === "done" ? <Check size={12} strokeWidth={1.75} />
            : step.status === "error" ? <X size={12} strokeWidth={1.75} className="text-danger" />
            : <span className={`size-1.5 rounded-full ${step.status === "waiting_approval" ? "bg-amber" : "bg-mint chat-pulse"}`} />}
        </span>
        <span className={step.status === "running" ? "text-primary" : ""}>{step.label}</span>
        {step.detail && step.status !== "error" && (
          <span className="max-w-[50%] truncate font-mono text-[11.5px]" title={step.detail}>
            · {step.detail}
          </span>
        )}
        {(step.status === "running" || step.durationMs != null) && <Timer step={step} />}
        {step.status === "error" && step.detail && (
          <span className="min-w-0 basis-full truncate pl-3.5 text-[12px] text-danger" title={step.detail}>
            {step.detail}
          </span>
        )}
      </li>)}
    </ol>}
  </div>;
}
