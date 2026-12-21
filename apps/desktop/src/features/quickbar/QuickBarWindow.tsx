import { useEffect, useRef, useState } from "react";
import { OctagonX, Send, ShieldAlert, Sparkles } from "lucide-react";
import { Select } from "../../components/ui";
import {
  emergencyStopAll,
  getPendingApprovalCount,
  handoffToMain,
  hideQuickbar,
  isTauriRuntime,
  listAgents,
} from "../../lib/tauri";
import type { AgentSummary } from "../../types";

export function QuickBarWindow() {
  const inTauri = isTauriRuntime();
  const [prompt, setPrompt] = useState("");
  const [agents, setAgents] = useState<AgentSummary[]>([]);
  const [selectedAgent, setSelectedAgent] = useState<string>("");
  const [pendingApprovals, setPendingApprovals] = useState(0);
  const [status, setStatus] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    inputRef.current?.focus();
    if (!inTauri) return;
    void listAgents().then(setAgents).catch(() => {});
    void getPendingApprovalCount().then(setPendingApprovals).catch(() => {});
  }, [inTauri]);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.preventDefault();
        if (inTauri) void hideQuickbar();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [inTauri]);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    const trimmed = prompt.trim();
    if (!trimmed) return;
    setPrompt("");
    const agent = selectedAgent || undefined;
    if (inTauri) {
      await handoffToMain({
        route: "chat",
        prompt: trimmed,
        agent: agent ?? null,
      });
    }
  }

  async function handleEmergencyStop() {
    if (!inTauri) return;
    try {
      const report = await emergencyStopAll();
      setStatus(`Stopped (${report.cancelledTasks} tasks)`);
    } catch (err) {
      setStatus(String(err));
    }
  }

  return (
    <div className="flex h-screen w-screen items-center justify-center bg-transparent p-2">
      <div className="w-full rounded-xl border border-border-strong bg-surface p-3 shadow-2xl">
        <form onSubmit={(e) => void handleSubmit(e)} className="flex items-center gap-2">
          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-mint/40 bg-mint-bg text-mint">
            <Sparkles className="h-4 w-4" strokeWidth={1.75} />
          </div>

          <Select
            ariaLabel="Target agent"
            size="sm"
            mono
            className="w-32 shrink-0"
            value={selectedAgent}
            onChange={setSelectedAgent}
            options={[
              { value: "", label: "@nexus", dot: "mint", mono: true },
              ...agents.map((a) => ({
                value: a.name,
                label: `@${a.name}`,
                mono: true,
              })),
            ]}
          />

          <input
            ref={inputRef}
            type="text"
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            placeholder="Ask NEXUS or dispatch a goal…"
            className="min-w-0 flex-1 bg-transparent text-sm text-primary placeholder:text-muted focus:outline-none"
          />

          <button
            type="submit"
            disabled={!prompt.trim()}
            className="inline-flex items-center gap-1 rounded-lg bg-mint px-3 py-1.5 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-40"
          >
            <Send className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>Run</span>
          </button>
        </form>

        <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-2 text-[11px]">
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => void handoffToMain({ route: "overview" })}
              className="rounded-md border border-border-subtle bg-canvas px-2 py-0.5 text-secondary hover:border-border-strong hover:text-primary"
            >
              Open Overview
            </button>
            <button
              type="button"
              onClick={() => void handoffToMain({ route: "tasks" })}
              className="rounded-md border border-border-subtle bg-canvas px-2 py-0.5 text-secondary hover:border-border-strong hover:text-primary"
            >
              Tasks
            </button>
            {pendingApprovals > 0 && (
              <button
                type="button"
                onClick={() => void handoffToMain({ route: "approvals" })}
                className="inline-flex items-center gap-1 rounded-full bg-amber-bg px-2 py-0.5 font-medium text-amber"
              >
                <ShieldAlert className="h-3 w-3" strokeWidth={1.75} />
                <span>Approvals ({pendingApprovals})</span>
              </button>
            )}
          </div>

          <div className="flex items-center gap-2">
            {status && <span className="font-mono text-danger">{status}</span>}
            <button
              type="button"
              onClick={() => void handleEmergencyStop()}
              className="inline-flex items-center gap-1 rounded-md bg-danger-bg px-2 py-0.5 font-medium text-danger hover:opacity-90"
            >
              <OctagonX className="h-3 w-3" strokeWidth={1.75} />
              <span>Emergency Stop</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
