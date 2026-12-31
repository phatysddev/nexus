import { useId, useState, type ReactNode } from "react";
import { ChevronRight, Info, RotateCcw } from "lucide-react";
import { redactSecrets } from "../../../lib/redact";
import type { AgentSummary } from "../../../types";
import type { SummaryMetric, UiMessage } from "../chat";
import { AgentCopyButton, agentActionClass } from "./AgentCopyButton";
import { AgentExecutionSummary, getExecutionDetails } from "./AgentExecutionSummary";
import { AgentRunProgress, AgentRunWarning, type AgentRunNotice } from "./AgentRunStatus";
import { SourceCitationBar } from "./SourceCitationBar";
import { StructuredSummaryStrip } from "./StructuredSummaryStrip";
import { UncertaintyNotice } from "./UncertaintyNotice";
import { extractSummaryMetrics, extractUncertaintyNotes } from "./structuredOutputUtils";

export function AgentOutputFrame({
  message, agentName, agents, progress, notice, onGeneral, noticeAction, onRegenerate, busy,
  chatExpandSummaryByDefault = false, summaryMetrics, uncertaintyNotes, showSourceReferences = true,
  onOpenKnowledge, children,
}: {
  message?: UiMessage;
  agentName?: string;
  agents: AgentSummary[];
  progress?: { label: string; detail?: string; startedAt: number };
  notice?: AgentRunNotice;
  onGeneral?: () => void;
  noticeAction?: ReactNode;
  onRegenerate?: () => void;
  busy?: boolean;
  chatExpandSummaryByDefault?: boolean;
  summaryMetrics?: SummaryMetric[];
  uncertaintyNotes?: string | string[];
  showSourceReferences?: boolean;
  onOpenKnowledge?: (filePath?: string) => void;
  children?: ReactNode;
}) {
  const detailsId = useId();
  const defaultOpen = chatExpandSummaryByDefault === true;
  const [disclosure, setDisclosure] = useState({ defaultOpen, expanded: defaultOpen });
  const expanded = disclosure.defaultOpen === defaultOpen ? disclosure.expanded : defaultOpen;
  if (disclosure.defaultOpen !== defaultOpen) {
    setDisclosure({ defaultOpen, expanded: defaultOpen });
  }
  const details = message && getExecutionDetails(message);
  const { duration, toolLabel } = details ?? {};
  const traceLabel = agentName || (toolLabel ? (duration ? "Worked for" : toolLabel) : undefined);
  const showTopTrace = Boolean(message && !message.steps?.length && traceLabel);
  const content = message?.content.trim() ? redactSecrets(message.content) : undefined;
  const metrics = summaryMetrics ?? extractSummaryMetrics(message);
  const uncertainty = uncertaintyNotes ?? extractUncertaintyNotes(message);

  function toggleDetails() {
    setDisclosure({ defaultOpen, expanded: !expanded });
  }

  const trace = message && details && (
    <div id={detailsId} hidden={!expanded}>
      {expanded && <AgentExecutionSummary message={message} details={details} agents={agents} />}
    </div>
  );
  const traceText = (
    <>
      <span className="min-w-0 wrap-anywhere">{traceLabel}</span>
      {duration && (
        <>
          {agentName && <span aria-hidden="true">·</span>}
          <span className="shrink-0 font-mono tabular-nums">{duration}</span>
        </>
      )}
      {!agentName && duration && toolLabel && <span className="font-mono tabular-nums">· {toolLabel}</span>}
    </>
  );

  return (
    <article aria-label={agentName ? `Assistant response · ${agentName}` : "Assistant response"} className="mx-auto w-full min-w-0 max-w-3xl">
      {notice && <AgentRunWarning notice={notice} action={noticeAction} />}
      {progress && <AgentRunProgress {...progress} />}
      {showTopTrace && (
        <div className="mb-1.5 text-[12.5px] text-muted">
          {details ? (
            <button
              type="button"
              aria-expanded={expanded}
              aria-controls={detailsId}
              onClick={toggleDetails}
              className="inline-flex max-w-full items-center gap-1.5 rounded-sm text-left outline-offset-2 transition-colors hover:text-secondary focus-visible:outline-2 focus-visible:outline-mint"
            >
              {traceText}
              <ChevronRight aria-hidden="true" size={13} strokeWidth={1.75} className={`shrink-0 transition-transform ${expanded ? "rotate-90" : ""}`} />
            </button>
          ) : <span className="inline-flex items-center gap-1.5">{traceText}</span>}
          {trace}
        </div>
      )}
      <StructuredSummaryStrip metrics={metrics} />
      {children && <div className="min-w-0 text-[13px] leading-relaxed wrap-anywhere text-primary">{children}</div>}
      <UncertaintyNotice notes={uncertainty} />
      {message && (
        <SourceCitationBar
          message={message}
          showSourceReferences={showSourceReferences}
          onOpenKnowledge={onOpenKnowledge}
        />
      )}
      {(content || onRegenerate || details || onGeneral) && (
        <div className="mt-2 flex flex-wrap items-center gap-1 text-muted" role="group" aria-label="Response actions">
          {content && <AgentCopyButton text={content} label="Copy response" />}
          {onRegenerate && (
            <button type="button" title="Regenerate" aria-label="Regenerate" className={agentActionClass} disabled={busy} onClick={onRegenerate}>
              <RotateCcw aria-hidden="true" size={14} strokeWidth={1.75} />
            </button>
          )}
          {details && (
            <button
              type="button"
              title="Execution details"
              aria-label="Execution details"
              aria-expanded={expanded}
              aria-controls={detailsId}
              className={`${agentActionClass} aria-expanded:text-secondary`}
              onClick={toggleDetails}
            >
              <Info aria-hidden="true" size={14} strokeWidth={1.75} />
            </button>
          )}
          {onGeneral && (
            <>
              <span aria-hidden="true" className="mx-0.5">·</span>
              <button type="button" onClick={onGeneral} className="rounded-sm px-1 py-1 text-[12px] outline-offset-2 transition-colors hover:text-primary focus-visible:outline-2 focus-visible:outline-mint">
                Run as general chat
              </button>
            </>
          )}
        </div>
      )}
      {!showTopTrace && trace}
    </article>
  );
}
