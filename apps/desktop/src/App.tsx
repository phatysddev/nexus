import { useCallback, useEffect, useRef, useState } from "react";
import { BudgetGauge } from "./components/BudgetGauge";
import { ChatView, type UiMessage } from "./components/ChatView";
import {
  type AgentSummary,
  type BudgetStatus,
  type ChatMessage,
  getBudgetStatus,
  getConfigDir,
  getCoreVersion,
  isTauriRuntime,
  listAgents,
  openConfigDir,
  revealArtifact,
  runAgent,
  sendChat,
} from "./lib/nexus";

function newId(): string {
  return crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
}

function App() {
  const [coreVersion, setCoreVersion] = useState<string | null>(null);
  const [configDir, setConfigDir] = useState<string>("~/.config/nexus");
  const [agents, setAgents] = useState<AgentSummary[]>([]);
  const [selectedAgent, setSelectedAgent] = useState<string | null>(null);
  const [budget, setBudget] = useState<BudgetStatus[]>([]);
  const [budgetLoading, setBudgetLoading] = useState(false);

  const [conversationId, setConversationId] = useState<string>(() => newId());
  const [messages, setMessages] = useState<UiMessage[]>([]);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const inTauri = isTauriRuntime();
  const initialSelectionDone = useRef(false);

  const refreshBudget = useCallback(async () => {
    if (!inTauri) return;
    setBudgetLoading(true);
    try {
      setBudget(await getBudgetStatus());
    } catch (e) {
      setError(String(e));
    } finally {
      setBudgetLoading(false);
    }
  }, [inTauri]);

  const refreshAgents = useCallback(async () => {
    if (!inTauri) return;
    try {
      const list = await listAgents();
      setAgents(list);
      if (!initialSelectionDone.current) {
        initialSelectionDone.current = true;
        const pixel = list.find((a) => a.name === "pixel-gen-style");
        if (pixel) {
          setSelectedAgent(pixel.name);
        }
      }
    } catch (e) {
      setError(String(e));
    }
  }, [inTauri]);

  useEffect(() => {
    if (!inTauri) return;
    void getCoreVersion().then(setCoreVersion).catch(() => {});
    void getConfigDir().then(setConfigDir).catch(() => {});
    void refreshAgents();
    void refreshBudget();

    const timer = window.setInterval(() => {
      void refreshBudget();
    }, 30_000);
    return () => window.clearInterval(timer);
  }, [inTauri, refreshAgents, refreshBudget]);

  async function handleOpenConfigDir() {
    if (!inTauri) return;
    try {
      await openConfigDir();
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleRevealArtifact(path: string) {
    if (!inTauri) return;
    try {
      await revealArtifact(path);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleSend(prompt: string) {
    if (!inTauri) {
      setError("Tauri backend is not attached in standalone browser preview.");
      return;
    }

    setError(null);
    const userMsg: UiMessage = {
      id: newId(),
      role: "user",
      content: prompt,
      agent: selectedAgent ?? undefined,
    };
    const nextMessages = [...messages, userMsg];
    setMessages(nextMessages);
    setSending(true);

    try {
      const history: ChatMessage[] = messages.map((m) => ({
        role: m.role,
        content: m.content,
      }));

      if (selectedAgent) {
        const res = await runAgent({
          conversationId,
          agentName: selectedAgent,
          prompt,
          history,
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            agent: res.agent,
            content: res.content,
            model: res.model,
            imageModel: res.imageModel,
            enhancedPrompt: res.enhancedPrompt,
            imageDataUrl: res.imageDataUrl,
            artifactPath: res.artifactPath,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
          },
        ]);
      } else {
        const res = await sendChat({
          conversationId,
          messages: [...history, { role: "user", content: prompt }],
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            content: res.content,
            model: res.model,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
          },
        ]);
      }
      await refreshBudget();
    } catch (e) {
      setError(String(e));
    } finally {
      setSending(false);
    }
  }

  function handleClearChat() {
    setMessages([]);
    setConversationId(newId());
    setError(null);
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-neutral-950 text-neutral-100">
      {/* Sidebar */}
      <aside className="flex w-76 shrink-0 flex-col gap-4 overflow-y-auto border-r border-neutral-800/80 bg-neutral-950 p-4">
        <div className="flex items-center justify-between px-1">
          <div className="flex items-center gap-2">
            <span className="inline-block h-2.5 w-2.5 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.7)]" />
            <span className="text-base font-bold tracking-tight">NEXUS</span>
          </div>
          <span className="rounded-md border border-neutral-800 bg-neutral-900 px-1.5 py-0.5 font-mono text-[10px] text-neutral-400">
            {coreVersion ? `v${coreVersion}` : "web"}
          </span>
        </div>

        {/* Budget Gauge */}
        <BudgetGauge
          statuses={budget}
          loading={budgetLoading}
          onRefresh={() => void refreshBudget()}
        />

        {/* Agent Selector Sidebar List */}
        <section className="rounded-xl border border-neutral-800 bg-neutral-900/70 p-3.5">
          <div className="mb-2.5 flex items-center justify-between">
            <h2 className="text-xs font-semibold uppercase tracking-wider text-neutral-400">
              Agents
            </h2>
            <button
              type="button"
              onClick={() => void refreshAgents()}
              className="rounded-md border border-neutral-800 bg-neutral-900 px-2 py-0.5 text-[11px] text-neutral-300 transition hover:border-neutral-700 hover:bg-neutral-800"
            >
              Reload
            </button>
          </div>

          <div className="space-y-1">
            <button
              type="button"
              onClick={() => setSelectedAgent(null)}
              className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs transition ${
                selectedAgent === null
                  ? "bg-indigo-600/20 font-medium text-indigo-200 ring-1 ring-indigo-500/40"
                  : "text-neutral-300 hover:bg-neutral-800/80"
              }`}
            >
              <span>General Chat</span>
              <span className="text-[10px] text-neutral-500">primary</span>
            </button>

            {agents.map((agent) => {
              const active = selectedAgent === agent.name;
              return (
                <button
                  key={agent.name}
                  type="button"
                  onClick={() => setSelectedAgent(agent.name)}
                  className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition ${
                    active
                      ? "bg-indigo-600/20 font-medium text-indigo-200 ring-1 ring-indigo-500/40"
                      : "text-neutral-300 hover:bg-neutral-800/80"
                  }`}
                >
                  <span className="truncate">@{agent.name}</span>
                  {agent.imageModel && (
                    <span className="shrink-0 rounded bg-violet-500/15 px-1.5 py-0.5 text-[10px] text-violet-300">
                      img
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </section>

        {/* Quick Access: Config Directory */}
        <section className="mt-auto rounded-xl border border-neutral-800 bg-neutral-900/70 p-3.5">
          <h2 className="text-xs font-semibold uppercase tracking-wider text-neutral-400">
            Data Sovereignty
          </h2>
          <p
            className="mt-1.5 truncate font-mono text-[11px] text-neutral-400"
            title={configDir}
          >
            {configDir}
          </p>
          <button
            type="button"
            onClick={() => void handleOpenConfigDir()}
            disabled={!inTauri}
            className="mt-2.5 w-full rounded-lg border border-neutral-700 bg-neutral-800 px-3 py-1.5 text-xs font-medium text-neutral-200 transition hover:bg-neutral-700 disabled:opacity-50"
          >
            Open ~/.config/nexus
          </button>
        </section>
      </aside>

      {/* Main Content */}
      <main className="flex min-w-0 flex-1 flex-col">
        {error && (
          <div className="flex items-center justify-between gap-3 border-b border-rose-500/30 bg-rose-950/60 px-6 py-2.5 text-xs text-rose-200">
            <span className="truncate">{error}</span>
            <button
              type="button"
              onClick={() => setError(null)}
              className="shrink-0 rounded px-1.5 py-0.5 text-rose-300 hover:bg-rose-900/60"
            >
              Dismiss
            </button>
          </div>
        )}

        <ChatView
          agents={agents}
          selectedAgent={selectedAgent}
          onSelectAgent={setSelectedAgent}
          messages={messages}
          sending={sending}
          onSend={handleSend}
          onRevealArtifact={(p) => void handleRevealArtifact(p)}
          onClearChat={handleClearChat}
        />
      </main>
    </div>
  );
}

export default App;
