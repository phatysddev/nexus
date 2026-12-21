import { Sparkles } from "lucide-react";
import { Button, Section, StatusPill } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import type { RoutingDecision } from "../../../types/chat";
import { formatAgentDisplayName } from "../../chat/chat";
import { isTauriRuntime } from "../api";
import { useRoutingPreview } from "../hooks/useRoutingPreview";
import { formatLabel } from "./AgentIdentity";

export function RoutingPlayground({ localOnly }: { localOnly: boolean }) {
  const { prompt, updatePrompt, decision, error, busy, test } = useRoutingPreview(localOnly);
  const canTest = isTauriRuntime() && !busy && Boolean(prompt.trim());

  return (
    <Section eyebrow="Routing playground" variant="bare">
      <form className="flex min-w-0 items-center gap-2 rounded-full border border-border-subtle bg-surface-recessed py-1.5 pr-1.5 pl-3.5 focus-within:border-mint/50"
        onSubmit={(event) => { event.preventDefault(); if (canTest) void test(); }}>
        <Sparkles className="size-4 shrink-0 text-mint" strokeWidth={1.75} />
        <input className="min-w-0 flex-1 bg-transparent px-1 py-1.5 text-[13px] text-primary outline-none placeholder:text-muted"
          aria-label="Routing test prompt" placeholder="Test how NEXUS routes a prompt…" value={prompt}
          onChange={(event) => updatePrompt(event.target.value)}
          disabled={busy} />
        <Button type="submit" variant="primary" disabled={!canTest}>{busy ? "Testing…" : "Test"}</Button>
      </form>
      {!isTauriRuntime() && <p className="text-xs text-muted">Routing previews are available in the desktop app.</p>}
      {error && <p role="alert" className="text-xs wrap-anywhere text-danger">{error}</p>}
      {decision && <RoutingResult decision={decision} />}
    </Section>
  );
}

function RoutingResult({ decision }: { decision: RoutingDecision }) {
  const winner = decision.selectedAgentName ?? decision.selectedAgentId;
  const scores = new Map(decision.scores.map(({ agent_id, score, reason }) => [agent_id, { score, reason }]));
  const candidates = new Map(decision.candidates.map(({ agentId, retrievalScore }) => [agentId, retrievalScore]));
  const ids = new Set([...candidates.keys(), ...scores.keys()]);

  return (
    <div aria-live="polite" className="highlight-top space-y-4 rounded-xl border border-border-subtle bg-surface p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="min-w-0">
          <p className="text-xs text-muted">Winning route</p>
          <h3 className="mt-1 text-base font-semibold wrap-anywhere text-primary">
            {winner ? formatAgentDisplayName(winner) : "General Chat"}
          </h3>
        </div>
        {decision.userIntent && <StatusPill label={formatLabel(decision.userIntent)} />}
      </div>
      <ul aria-label="Routing scores" className="space-y-2.5">
        <ScoreBar label="General Chat" score={decision.generalChatScore} selected={!winner} />
        {[...ids].map((id) => {
          const result = scores.get(id);
          const retrieval = candidates.get(id);
          return (
            <ScoreBar key={id} label={formatAgentDisplayName(id)} score={result?.score ?? retrieval ?? null}
              selected={id === decision.selectedAgentId} localMatch={!result && retrieval !== undefined}
              reason={result ? redactSecrets(result.reason) : undefined} />
          );
        })}
      </ul>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-1 border-t border-border-subtle pt-3 text-xs text-secondary">
        <span>Decision model <span className="font-mono wrap-anywhere text-primary">{redactSecrets(decision.decisionModelUsed ?? "—")}</span></span>
        <span className="tabular-nums">{decision.latencyMs} ms</span>
      </div>
      {decision.reason && <p className="text-xs leading-relaxed wrap-anywhere text-secondary">{redactSecrets(decision.reason)}</p>}
    </div>
  );
}

function ScoreBar({ label, score, selected, localMatch, reason }: {
  label: string;
  score: number | null;
  selected: boolean;
  localMatch?: boolean;
  reason?: string;
}) {
  const value = score === null ? null : Math.max(0, Math.min(1, score));
  return (
    <li className="grid grid-cols-[minmax(0,1fr)_minmax(48px,1fr)_2.5rem] items-center gap-3 text-xs" title={reason}>
      <span className={selected ? "wrap-anywhere text-mint" : "wrap-anywhere text-secondary"}>
        {label}{localMatch && <span className="ml-1.5 text-[10px] text-muted">Local match</span>}
      </span>
      <span aria-hidden="true" className="h-1.5 overflow-hidden rounded-full bg-surface-recessed">
        {value !== null && <span className={`block h-full rounded-full ${selected ? "bg-mint" : "bg-muted"}`} style={{ width: `${value * 100}%` }} />}
      </span>
      <span className="text-right font-mono tabular-nums text-secondary">{value?.toFixed(2) ?? "—"}</span>
    </li>
  );
}
