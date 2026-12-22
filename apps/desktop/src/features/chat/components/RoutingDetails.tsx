import type { RoutingDecision } from "../../../types/chat";
import { ChatDataTable } from "./ChatDataTable";

const INTENT_LABELS: Record<NonNullable<RoutingDecision["userIntent"]>, string> = {
  inspect_visual_assets: "Inspect recent images",
  informational_advice: "Informational advice",
  generate_visual_asset: "Generate a visual asset",
  edit_existing_visual_asset: "edit_existing_visual_asset",
  execute_tool_workflow: "Execute a tool workflow",
  code_workspace_task: "Code workspace task",
  general_conversation: "General conversation",
};

export function RoutingScores({ decision }: { decision: RoutingDecision }) {
  const scoreById = new Map(decision.scores.map((entry) => [entry.agent_id, entry]));
  return (
    <div className="space-y-2 border-t border-border-subtle pt-2.5 text-[11px] text-secondary">
      <div className="font-medium text-primary">Routing scores</div>
      <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
        <dt className="text-muted">Detected intent</dt><dd>{decision.userIntent ? INTENT_LABELS[decision.userIntent] : "—"}</dd>
        <dt className="text-muted">General chat score</dt><dd className="tabular-nums">{decision.generalChatScore?.toFixed(2) ?? "—"}</dd>
        <dt className="text-muted">Decision model</dt><dd className="break-all">{decision.decisionModelUsed ?? "—"}</dd>
        <dt className="text-muted">RAG candidates</dt><dd>{decision.candidateCount}</dd>
        <dt className="text-muted">Latency</dt><dd>{decision.latencyMs} ms</dd>
        <dt className="text-muted">Reason</dt><dd className="break-words">{decision.reason}</dd>
      </dl>
      {decision.candidates.length > 0 && (
        <ChatDataTable
          caption="Routing candidates"
          headers={["Agent", "Local match", "Score"]}
          alignments={["left", "right", "right"]}
          rawRows={decision.candidates.map((candidate) => {
            const entry = scoreById.get(candidate.agentId);
            const selected = candidate.agentId === decision.selectedAgentId ? " (selected)" : "";
            return [
              candidate.agentId,
              candidate.retrievalScore.toFixed(2),
              `${entry?.score.toFixed(2) ?? "—"}${selected}`,
            ];
          })}
          rows={decision.candidates.map((candidate) => {
            const entry = scoreById.get(candidate.agentId);
            return [
              <span key="id" className="font-mono break-all">{candidate.agentId}</span>,
              candidate.retrievalScore.toFixed(2),
              <span key="score" title={entry?.reason}>
                {entry?.score.toFixed(2) ?? "—"}
                {candidate.agentId === decision.selectedAgentId && (
                  <span className="text-[var(--accent-mint)]"> (selected)</span>
                )}
              </span>,
            ];
          })}
        />
      )}
    </div>
  );
}
