import { useEffect, useRef, useState } from "react";
import {
  ArrowUp,
  AtSign,
  BookOpen,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  ExternalLink,
  EyeOff,
  FolderOpen,
  ImageIcon,
  Mail,
  Paperclip,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  Sparkles,
  Wrench,
  X,
} from "lucide-react";
import {
  type AgentSummary,
  type ApprovalRecord,
  type ChatMessage,
  type ModelTiers,
  type SourceCitation,
  type ToolCallTrace,
  isTauriRuntime,
  revealArtifact,
  runAgent,
  runGenerativeAgent,
  sendChat,
} from "../lib/nexus";
import { StatusPill } from "../components/ui";

interface UiMessage {
  id: string;
  role: "user" | "assistant";
  content: string;
  sourcePrompt?: string;
  agent?: string;
  model?: string;
  tier?: string;
  imageModel?: string | null;
  enhancedPrompt?: string | null;
  imageDataUrl?: string | null;
  artifactPath?: string | null;
  brainSources?: string[];
  inputTokens?: number;
  cachedTokens?: number;
  outputTokens?: number;
  costUsd?: number;
  fellBack?: boolean;
  statusMessage?: string | null;
  toolCalls?: ToolCallTrace[];
  citations?: SourceCitation[];
  pendingApprovals?: ApprovalRecord[];
}

function formatAgentDisplayName(slug: string): string {
  return slug
    .split("-")
    .map((part) => (part ? part[0].toUpperCase() + part.slice(1) : ""))
    .join(" ");
}

function renderInlineMarkdown(text: string): React.ReactNode[] {
  const parts = text.split(/(\*\*[^*]+\*\*|`[^`]+`)/g);
  return parts.map((part, idx) => {
    if (part.startsWith("**") && part.endsWith("**") && part.length > 4) {
      return (
        <strong key={idx} className="font-semibold text-primary">
          {part.slice(2, -2)}
        </strong>
      );
    }
    if (part.startsWith("`") && part.endsWith("`") && part.length > 2) {
      return (
        <code
          key={idx}
          className="rounded bg-canvas px-1.5 py-0.5 font-mono text-[12px] text-mint"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    return <span key={idx}>{part}</span>;
  });
}

function parseTableRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((c) => c.trim());
}

function isSeparatorRow(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes("|") || !trimmed.includes("-")) return false;
  return /^\|?[\s:|-]+\|?$/.test(trimmed);
}

function MarkdownMessage({ content }: { content: string }) {
  const lines = content.split("\n");
  const blocks: React.ReactNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];

    // Markdown pipe table
    if (
      line.trim().startsWith("|") &&
      i + 1 < lines.length &&
      isSeparatorRow(lines[i + 1])
    ) {
      const headers = parseTableRow(line);
      const alignments = parseTableRow(lines[i + 1]).map((cell) => {
        if (cell.endsWith(":") && !cell.startsWith(":")) return "right";
        if (cell.startsWith(":") && cell.endsWith(":")) return "center";
        return "left";
      });
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().startsWith("|")) {
        rows.push(parseTableRow(lines[i]));
        i += 1;
      }

      blocks.push(
        <div
          key={`tbl-${i}`}
          className="my-3 overflow-x-auto rounded-lg border border-border-subtle bg-canvas"
        >
          <table className="w-full border-collapse text-left text-[13px]">
            <thead>
              <tr className="border-b border-border-subtle bg-surface-elevated/60">
                {headers.map((h, colIdx) => (
                  <th
                    key={colIdx}
                    className={`px-3.5 py-2 text-[11px] font-semibold uppercase tracking-wider text-muted ${
                      alignments[colIdx] === "right"
                        ? "text-right"
                        : alignments[colIdx] === "center"
                          ? "text-center"
                          : "text-left"
                    }`}
                  >
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody className="divide-y divide-border-subtle">
              {rows.map((row, rowIdx) => (
                <tr
                  key={rowIdx}
                  className="transition-colors hover:bg-surface-elevated/40"
                >
                  {headers.map((_, colIdx) => {
                    const cell = row[colIdx] ?? "";
                    const isNumeric =
                      alignments[colIdx] === "right" ||
                      /\b(THB|USD|฿|\$)\b/.test(cell);
                    return (
                      <td
                        key={colIdx}
                        className={`px-3.5 py-2 text-primary ${
                          alignments[colIdx] === "right"
                            ? "text-right"
                            : alignments[colIdx] === "center"
                              ? "text-center"
                              : "text-left"
                        } ${isNumeric ? "font-mono tabular-nums" : ""}`}
                      >
                        {renderInlineMarkdown(cell)}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        </div>,
      );
      continue;
    }

    // Headings
    const headingMatch = line.match(/^(#{1,3})\s+(.+)$/);
    if (headingMatch) {
      blocks.push(
        <h3
          key={`h-${i}`}
          className="mt-2 mb-1 text-sm font-semibold text-primary"
        >
          {renderInlineMarkdown(headingMatch[2])}
        </h3>,
      );
      i += 1;
      continue;
    }

    // Bullet list items
    if (/^\s*[-*]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*]\s+/, ""));
        i += 1;
      }
      blocks.push(
        <ul key={`ul-${i}`} className="my-1.5 list-disc space-y-1 pl-5">
          {items.map((item, idx) => (
            <li key={idx}>{renderInlineMarkdown(item)}</li>
          ))}
        </ul>,
      );
      continue;
    }

    if (line.trim() === "") {
      i += 1;
      continue;
    }

    // Paragraph lines
    const paraLines: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() !== "" &&
      !lines[i].trim().startsWith("|") &&
      !/^#{1,3}\s+/.test(lines[i]) &&
      !/^\s*[-*]\s+/.test(lines[i])
    ) {
      paraLines.push(lines[i]);
      i += 1;
    }
    blocks.push(
      <p key={`p-${i}`} className="whitespace-pre-wrap">
        {renderInlineMarkdown(paraLines.join("\n"))}
      </p>,
    );
  }

  return <div className="space-y-2">{blocks}</div>;
}

interface ChatViewProps {
  agents: AgentSummary[];
  selectedAgent: string | null;
  onSelectAgent: (name: string | null) => void;
  models: ModelTiers | null;
  temporaryChat: boolean;
  initialDraft?: string | null;
  onConsumeInitialDraft?: () => void;
  onAfterSend: () => Promise<void>;
  onOpenApprovals?: () => void;
}

function newId(): string {
  return crypto.randomUUID?.() ?? `${Date.now()}-${Math.random()}`;
}

export function ChatView({
  agents,
  selectedAgent,
  onSelectAgent,
  models,
  temporaryChat,
  initialDraft,
  onConsumeInitialDraft,
  onAfterSend,
  onOpenApprovals,
}: ChatViewProps) {
  const [conversationId, setConversationId] = useState<string>(() => newId());
  const [messages, setMessages] = useState<UiMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [selectedModel, setSelectedModel] = useState<string>("");
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [previewImage, setPreviewImage] = useState<{
    url: string;
    title: string;
  } | null>(null);
  const endRef = useRef<HTMLDivElement | null>(null);

  const inTauri = isTauriRuntime();
  const activeAgent = agents.find((a) => a.name === selectedAgent) ?? null;
  const enabledAgents = agents.filter((a) => a.enabled);

  // Match the header pill to the exact resolved image model used by router.rs
  // (preferring the latest executed imageModel for the active agent if a fallback occurred).
  const latestActiveRunImageModel = activeAgent
    ? [...messages]
        .reverse()
        .find(
          (m) =>
            m.role === "assistant" &&
            m.agent === activeAgent.name &&
            Boolean(m.imageModel),
        )?.imageModel
    : null;
  const headerImageModel =
    latestActiveRunImageModel ?? activeAgent?.imageModel ?? null;

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages.length, sending]);

  useEffect(() => {
    if (initialDraft) {
      setDraft(initialDraft);
      onConsumeInitialDraft?.();
    }
  }, [initialDraft, onConsumeInitialDraft]);

  const modelChoices = Array.from(
    new Set(
      [
        models?.primary,
        models?.triage,
        models?.planning,
        models?.multimodal,
        models?.fallback,
      ].filter((m): m is string => Boolean(m)),
    ),
  );

  const starterPrompt =
    activeAgent?.name === "pixel-gen-style"
      ? "Create a Pixel Art mage character for my game"
      : activeAgent?.name === "my-subscription"
        ? "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?"
        : "Summarize what you know about me from my Personal Brain.";

  async function submitPrompt(rawPrompt: string) {
    const prompt = rawPrompt.trim();
    if (!prompt || sending) return;

    if (!inTauri) {
      setError("Tauri backend is not attached in standalone browser preview.");
      return;
    }

    setError(null);
    setDraft("");

    const userMsg: UiMessage = {
      id: newId(),
      role: "user",
      content: prompt,
      agent: activeAgent?.name,
    };
    const priorHistory: ChatMessage[] = messages.map((m) => ({
      role: m.role,
      content: m.content,
    }));

    setMessages((prev) => [...prev, userMsg]);
    setSending(true);

    try {
      if (
        activeAgent &&
        (activeAgent.archetype === "generative" || Boolean(activeAgent.imageModel))
      ) {
        const res = await runGenerativeAgent({
          conversationId,
          agentName: activeAgent.name,
          prompt,
          history: priorHistory,
          temporary: temporaryChat,
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            sourcePrompt: prompt,
            agent: res.agent,
            content: res.content,
            model: res.model,
            tier: res.tier,
            imageModel: res.imageModel,
            enhancedPrompt: res.enhancedPrompt,
            imageDataUrl: res.imageDataUrl,
            artifactPath: res.artifactPath,
            brainSources: res.brainSources,
            inputTokens: res.inputTokens,
            cachedTokens: res.cachedTokens,
            outputTokens: res.outputTokens,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
          },
        ]);
      } else if (activeAgent) {
        const res = await runAgent({
          conversationId,
          agentName: activeAgent.name,
          prompt,
          history: priorHistory,
          temporary: temporaryChat,
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            sourcePrompt: prompt,
            agent: res.agent,
            content: res.content,
            model: res.model,
            tier: res.tier,
            brainSources: res.brainSources,
            inputTokens: res.inputTokens,
            cachedTokens: res.cachedTokens,
            outputTokens: res.outputTokens,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
            statusMessage: res.statusMessage,
            toolCalls: res.toolCalls,
            citations: res.citations,
            pendingApprovals: res.pendingApprovals,
          },
        ]);
      } else {
        const res = await sendChat({
          conversationId,
          messages: [...priorHistory, { role: "user", content: prompt }],
          model: selectedModel || undefined,
          temporary: temporaryChat,
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            sourcePrompt: prompt,
            content: res.content,
            model: res.model,
            tier: res.tier,
            brainSources: res.brainSources,
            inputTokens: res.inputTokens,
            cachedTokens: res.cachedTokens,
            outputTokens: res.outputTokens,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
          },
        ]);
      }
      await onAfterSend();
    } catch (e) {
      setError(String(e));
    } finally {
      setSending(false);
    }
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void submitPrompt(draft);
    }
  }

  function handleNewChat() {
    setMessages([]);
    setConversationId(newId());
    setError(null);
  }

  async function handleReveal(path: string) {
    try {
      await revealArtifact(path);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleCopyPath(msgId: string, path: string) {
    try {
      await navigator.clipboard.writeText(path);
      setCopiedId(msgId);
      window.setTimeout(() => {
        setCopiedId((cur) => (cur === msgId ? null : cur));
      }, 2000);
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-canvas">
      {/* Agent Status Bar */}
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border-subtle bg-sidebar/60 px-6 py-2.5">
        <div className="flex min-w-0 items-center gap-2.5">
          <StatusPill
            tone={activeAgent ? "mint" : "neutral"}
            dot
            label={activeAgent ? `@${activeAgent.name}` : "General Chat"}
          />
          {activeAgent && (
            <span className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 text-[11px] font-medium capitalize text-secondary">
              {activeAgent.archetype}
            </span>
          )}
          {headerImageModel && (
            <span className="inline-flex items-center gap-1 rounded-full bg-mint-bg px-2 py-0.5 font-mono text-[11px] font-medium text-mint">
              <ImageIcon className="h-3 w-3" strokeWidth={1.75} />
              {headerImageModel}
            </span>
          )}
          <span className="hidden truncate text-xs text-muted sm:inline">
            {activeAgent
              ? activeAgent.description
              : `Routing via ${selectedModel || models?.primary || "primary tier"}`}
          </span>
        </div>

        <div className="flex items-center gap-2">
          {temporaryChat && (
            <StatusPill tone="amber" dot label="Temporary · Memory off" />
          )}
          {messages.length > 0 && (
            <button
              type="button"
              onClick={handleNewChat}
              disabled={sending}
              className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-2.5 py-1 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
            >
              <RotateCcw className="h-3.5 w-3.5" strokeWidth={1.75} />
              New Chat
            </button>
          )}
        </div>
      </div>

      {/* Error Banner */}
      {error && (
        <div className="flex items-start justify-between gap-3 border-b border-danger/30 bg-danger-bg px-6 py-2 text-xs text-danger">
          <span className="min-w-0 break-words">{error}</span>
          <button
            type="button"
            onClick={() => setError(null)}
            className="shrink-0 rounded px-1.5 py-0.5 hover:bg-danger/20"
          >
            Dismiss
          </button>
        </div>
      )}

      {/* Centered Message Stream */}
      <div className="flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto max-w-3xl space-y-5">
          {messages.length === 0 ? (
            <div className="flex min-h-[360px] flex-col items-center justify-center">
              <div className="w-full max-w-lg rounded-xl border border-border-subtle bg-surface p-6 text-center">
                <div className="mx-auto flex h-10 w-10 items-center justify-center rounded-full border border-mint/40 bg-mint-bg">
                  {temporaryChat ? (
                    <EyeOff className="h-4 w-4 text-mint" strokeWidth={1.75} />
                  ) : (
                    <Sparkles className="h-4 w-4 text-mint" strokeWidth={1.75} />
                  )}
                </div>

                <h1 className="mt-4 text-lg font-semibold tracking-tight text-primary">
                  {activeAgent
                    ? `Ready to run @${activeAgent.name}`
                    : "Ask NEXUS anything"}
                </h1>
                <p className="mx-auto mt-1.5 max-w-md text-[13px] leading-relaxed text-secondary">
                  {temporaryChat
                    ? "Temporary Chat is active. Messages in this thread will not be persisted to SQLite or Personal Brain."
                    : headerImageModel
                      ? "Enhances prompts with your Art Bible, generates assets via your configured image model, and saves PNG artifacts locally."
                      : "Routes across OpenAI & Gemini with Personal Brain context, prompt caching, and monthly budget enforcement."}
                </p>

                <button
                  type="button"
                  onClick={() => void submitPrompt(starterPrompt)}
                  disabled={sending}
                  className="mt-5 inline-flex items-center gap-2 rounded-lg border border-mint/30 bg-mint-bg px-3.5 py-2 text-xs font-medium text-mint transition-opacity hover:opacity-90 disabled:opacity-50"
                >
                  <Sparkles className="h-3.5 w-3.5" strokeWidth={1.75} />
                  <span>Try: “{starterPrompt}”</span>
                </button>
              </div>
            </div>
          ) : (
            messages.map((msg) => {
              const isUser = msg.role === "user";

              if (isUser) {
                return (
                  <div key={msg.id} className="flex flex-col items-end">
                    <div className="max-w-[82%] rounded-xl border border-border-strong bg-surface-elevated px-4 py-3 text-[13px] leading-relaxed text-primary">
                      {msg.agent && (
                        <div className="mb-1 font-mono text-[11px] font-medium text-mint">
                          @{msg.agent}
                        </div>
                      )}
                      <p className="whitespace-pre-wrap">{msg.content}</p>
                    </div>
                  </div>
                );
              }

              const pipelineLabel = msg.imageModel
                ? `${msg.model ?? "-"} → ${msg.imageModel}`
                : (msg.model ?? "-");
              const isCopied = copiedId === msg.id;

              return (
                <div key={msg.id} className="space-y-2.5">
                  {/* Agent Routing Banner */}
                  {(msg.agent || msg.model) && (
                    <div className="inline-flex flex-wrap items-center gap-2 rounded-full border border-border-subtle bg-surface px-3 py-1 text-[11px] text-secondary">
                      <Sparkles className="h-3 w-3 text-mint" strokeWidth={1.75} />
                      <span>
                        {msg.agent
                          ? `${formatAgentDisplayName(msg.agent)} agent selected`
                          : "NEXUS Router"}
                      </span>
                      {msg.statusMessage && (
                        <>
                          <span className="text-muted">·</span>
                          <span className="text-mint">{msg.statusMessage}</span>
                        </>
                      )}
                      {msg.model && (
                        <>
                          <span className="text-muted">·</span>
                          <span className="font-mono text-primary">
                            {msg.model}
                          </span>
                        </>
                      )}
                      {msg.imageModel && (
                        <>
                          <span className="text-muted">→</span>
                          <span className="font-mono text-mint">
                            {msg.imageModel}
                          </span>
                        </>
                      )}
                      {msg.fellBack && (
                        <span className="rounded-full bg-amber-bg px-1.5 py-0.5 text-[10px] font-medium text-amber">
                          fallback
                        </span>
                      )}
                    </div>
                  )}

                  {/* Assistant Body */}
                  <div className="rounded-xl border border-border-subtle bg-surface px-4 py-3.5 text-[13px] leading-relaxed text-primary">
                    <MarkdownMessage content={msg.content} />

                    {/* Awaiting Approval Card */}
                    {msg.pendingApprovals && msg.pendingApprovals.length > 0 && (
                      <div className="mt-3.5 rounded-xl border border-amber/35 bg-amber-bg p-3.5">
                        <div className="flex flex-wrap items-center justify-between gap-2">
                          <div className="flex items-center gap-2 text-xs font-semibold text-amber">
                            <ShieldAlert
                              className="h-4 w-4 shrink-0"
                              strokeWidth={1.75}
                            />
                            <span>Awaiting approval</span>
                          </div>
                          <StatusPill
                            tone="amber"
                            label={
                              msg.pendingApprovals[0].riskLevel === "high"
                                ? "High Risk · External Write"
                                : "Medium Risk"
                            }
                          />
                        </div>

                        <div className="mt-2 space-y-1 text-xs text-primary">
                          {msg.pendingApprovals.map((ap) => (
                            <div
                              key={ap.id}
                              className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-amber/20 bg-surface/80 px-3 py-2"
                            >
                              <div className="min-w-0">
                                <div className="font-medium">
                                  {ap.actionLabel}
                                </div>
                                <div className="truncate font-mono text-[11px] text-secondary">
                                  {ap.destination} · {ap.runId}
                                </div>
                              </div>
                              {onOpenApprovals && (
                                <button
                                  type="button"
                                  onClick={onOpenApprovals}
                                  className="shrink-0 rounded-lg bg-amber px-2.5 py-1 text-[11px] font-semibold text-canvas hover:opacity-90"
                                >
                                  Review in Approvals
                                </button>
                              )}
                            </div>
                          ))}
                        </div>
                      </div>
                    )}

                    {/* Source Citation Chips */}
                    {msg.citations && msg.citations.length > 0 && (
                      <div className="mt-3 flex flex-wrap items-center gap-1.5">
                        {msg.citations.map((cit) => (
                          <span
                            key={`${cit.serverId}-${cit.label}`}
                            className="inline-flex items-center gap-1.5 rounded-full border border-mint/30 bg-mint-bg px-2.5 py-0.5 text-[11px] font-medium text-mint"
                          >
                            <Mail className="h-3 w-3" strokeWidth={1.75} />
                            <span>
                              {cit.label} · {cit.count} sources
                            </span>
                          </span>
                        ))}
                      </div>
                    )}

                    {/* Generated Image Artifact Card */}
                    {msg.imageDataUrl && (
                      <div className="mt-3.5 overflow-hidden rounded-xl border border-border-subtle bg-canvas">
                        <div className="flex items-center justify-center bg-[radial-gradient(#1F262E_1px,transparent_1px)] p-3 [background-size:14px_14px]">
                          <img
                            src={msg.imageDataUrl}
                            alt={msg.enhancedPrompt ?? "Generated artifact"}
                            className="max-h-96 rounded-lg object-contain"
                          />
                        </div>

                        <div className="space-y-2.5 border-t border-border-subtle bg-surface px-3.5 py-3 text-xs">
                          {msg.artifactPath && (
                            <div
                              className="truncate font-mono text-[11px] text-muted"
                              title={msg.artifactPath}
                            >
                              {msg.artifactPath}
                            </div>
                          )}

                          <div className="flex flex-wrap items-center justify-between gap-2">
                            <div className="flex flex-wrap items-center gap-1.5">
                              {msg.artifactPath && (
                                <>
                                  <button
                                    type="button"
                                    onClick={() =>
                                      void handleReveal(msg.artifactPath!)
                                    }
                                    className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
                                  >
                                    <FolderOpen
                                      className="h-3 w-3 text-mint"
                                      strokeWidth={1.75}
                                    />
                                    Open folder
                                  </button>

                                  <button
                                    type="button"
                                    onClick={() =>
                                      void handleCopyPath(
                                        msg.id,
                                        msg.artifactPath!,
                                      )
                                    }
                                    className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
                                  >
                                    {isCopied ? (
                                      <Check
                                        className="h-3 w-3 text-mint"
                                        strokeWidth={1.75}
                                      />
                                    ) : (
                                      <Copy
                                        className="h-3 w-3"
                                        strokeWidth={1.75}
                                      />
                                    )}
                                    {isCopied ? "Copied" : "Copy path"}
                                  </button>
                                </>
                              )}

                              {msg.sourcePrompt && (
                                <button
                                  type="button"
                                  disabled={sending}
                                  onClick={() =>
                                    void submitPrompt(msg.sourcePrompt!)
                                  }
                                  className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
                                >
                                  <RefreshCw
                                    className="h-3 w-3"
                                    strokeWidth={1.75}
                                  />
                                  Regenerate
                                </button>
                              )}
                            </div>

                            <button
                              type="button"
                              onClick={() =>
                                setPreviewImage({
                                  url: msg.imageDataUrl!,
                                  title:
                                    msg.enhancedPrompt ?? "Generated Artifact",
                                })
                              }
                              className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
                            >
                              <ExternalLink
                                className="h-3 w-3"
                                strokeWidth={1.75}
                              />
                              Open preview
                            </button>
                          </div>
                        </div>
                      </div>
                    )}

                    {/* Collapsible Agent execution summary */}
                    <details className="group mt-3 border-t border-border-subtle pt-2.5 text-[11px] text-secondary">
                      <summary className="flex cursor-pointer list-none items-center gap-1.5 select-none text-muted hover:text-secondary">
                        <ChevronRight
                          className="h-3.5 w-3.5 transition-transform group-open:rotate-90"
                          strokeWidth={1.75}
                        />
                        <span className="font-medium">
                          Agent execution summary
                        </span>
                        <span className="truncate font-mono text-[10px] text-muted">
                          {pipelineLabel}
                        </span>
                        {msg.costUsd !== undefined && (
                          <span className="ml-auto shrink-0 font-mono text-secondary tabular-nums">
                            ${msg.costUsd.toFixed(4)}
                          </span>
                        )}
                      </summary>

                      <div className="mt-2.5 space-y-3 rounded-lg border border-border-subtle bg-canvas p-3">
                        {/* Model Pipeline, Tier, Tokens & Cost */}
                        <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-4">
                          <div>
                            <div className="text-[10px] uppercase tracking-wider text-muted">
                              Model Pipeline
                            </div>
                            <div className="mt-0.5 break-all font-mono text-primary">
                              {pipelineLabel}
                            </div>
                          </div>
                          <div>
                            <div className="text-[10px] uppercase tracking-wider text-muted">
                              Tier
                            </div>
                            <div className="mt-0.5 font-mono text-primary">
                              {msg.tier ?? "primary"}
                            </div>
                          </div>
                          <div>
                            <div className="text-[10px] uppercase tracking-wider text-muted">
                              Tokens (In / Cached / Out)
                            </div>
                            <div className="mt-0.5 font-mono text-primary tabular-nums">
                              {msg.inputTokens ?? 0} / {msg.cachedTokens ?? 0} /{" "}
                              {msg.outputTokens ?? 0}
                            </div>
                          </div>
                          <div>
                            <div className="text-[10px] uppercase tracking-wider text-muted">
                              Est. Cost (USD)
                            </div>
                            <div className="mt-0.5 font-mono text-mint tabular-nums">
                              ${(msg.costUsd ?? 0).toFixed(5)}
                            </div>
                          </div>
                        </div>

                        {/* Referenced Personal Brain Citation Chips */}
                        <div className="border-t border-border-subtle pt-2.5">
                          <div className="mb-1.5 text-[10px] uppercase tracking-wider text-muted">
                            Referenced Personal Brain
                          </div>
                          {msg.brainSources && msg.brainSources.length > 0 ? (
                            <div className="flex flex-wrap gap-1.5">
                              {msg.brainSources.map((src) => (
                                <span
                                  key={src}
                                  className="inline-flex items-center gap-1 rounded-full border border-border-subtle bg-surface px-2.5 py-0.5 font-mono text-[11px] text-secondary"
                                >
                                  <BookOpen
                                    className="h-3 w-3 text-mint"
                                    strokeWidth={1.75}
                                  />
                                  {src}
                                </span>
                              ))}
                            </div>
                          ) : (
                            <span className="text-[11px] text-muted">
                              No Personal Brain files referenced
                            </span>
                          )}
                        </div>

                        {/* Executed MCP Tool Calls */}
                        {msg.toolCalls && msg.toolCalls.length > 0 && (
                          <div className="border-t border-border-subtle pt-2.5">
                            <div className="mb-1.5 text-[10px] uppercase tracking-wider text-muted">
                              MCP Tool Calls
                            </div>
                            <div className="flex flex-wrap gap-1.5">
                              {msg.toolCalls.map((tc, idx) => (
                                <span
                                  key={`${tc.serverId}-${tc.toolName}-${idx}`}
                                  className="inline-flex items-center gap-1.5 rounded-full border border-border-subtle bg-surface px-2.5 py-0.5 font-mono text-[11px] text-secondary"
                                >
                                  <Wrench
                                    className="h-3 w-3 text-mint"
                                    strokeWidth={1.75}
                                  />
                                  <span>
                                    {tc.serverId}:{tc.toolName}
                                  </span>
                                  <span className="text-mint">
                                    ({tc.status})
                                  </span>
                                </span>
                              ))}
                            </div>
                          </div>
                        )}

                        {/* Enhanced Image Prompt */}
                        {msg.enhancedPrompt && (
                          <div className="border-t border-border-subtle pt-2.5">
                            <div className="mb-1 text-[10px] uppercase tracking-wider text-muted">
                              Enhanced Image Prompt
                            </div>
                            <p className="leading-relaxed text-secondary">
                              {msg.enhancedPrompt}
                            </p>
                          </div>
                        )}
                      </div>
                    </details>
                  </div>
                </div>
              );
            })
          )}

          {sending && (
            <div className="inline-flex items-center gap-2 rounded-xl border border-border-subtle bg-surface px-4 py-2.5 text-xs text-secondary">
              <span className="h-2 w-2 animate-pulse rounded-full bg-mint" />
              <span>
                {headerImageModel
                  ? `Running @${activeAgent?.name} via ${headerImageModel}…`
                  : activeAgent?.name === "my-subscription"
                    ? "My Subscription agent selected · Analyzing authorized Gmail receipts…"
                    : activeAgent
                      ? `${formatAgentDisplayName(activeAgent.name)} agent selected · Processing request…`
                      : "Routing request…"}
              </span>
            </div>
          )}

          <div ref={endRef} />
        </div>
      </div>

      {/* Composer */}
      <div className="border-t border-border-subtle bg-canvas px-6 py-4">
        <div className="mx-auto max-w-3xl rounded-xl border border-border-subtle bg-surface p-3 focus-within:border-border-strong">
          <textarea
            rows={2}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={handleKeyDown}
            disabled={sending}
            placeholder={
              activeAgent
                ? `Message @${activeAgent.name}…`
                : "Ask NEXUS anything..."
            }
            className="max-h-40 min-h-[44px] w-full resize-none bg-transparent px-1.5 py-1 text-[13px] text-primary placeholder:text-muted focus:outline-none disabled:opacity-60"
          />

          <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-2.5">
            <div className="flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                title="Attachments (coming soon)"
                className="inline-flex h-8 w-8 items-center justify-center rounded-lg border border-border-subtle bg-canvas text-secondary transition-colors hover:border-border-strong hover:text-primary"
              >
                <Paperclip className="h-4 w-4" strokeWidth={1.75} />
              </button>

              {/* @ Agent Selector */}
              <div className="relative flex items-center rounded-lg border border-border-subtle bg-canvas px-2">
                <AtSign
                  className="h-3.5 w-3.5 shrink-0 text-mint"
                  strokeWidth={1.75}
                />
                <select
                  aria-label="Select Agent"
                  value={selectedAgent ?? ""}
                  onChange={(e) => onSelectAgent(e.target.value || null)}
                  disabled={sending}
                  className="h-8 appearance-none bg-transparent pl-1.5 pr-5 text-xs font-medium text-primary outline-none"
                >
                  <option value="" className="bg-surface text-primary">
                    General Chat
                  </option>
                  {enabledAgents.map((a) => (
                    <option
                      key={a.name}
                      value={a.name}
                      className="bg-surface text-primary"
                    >
                      {a.name}
                      {a.imageModel ? " (Image)" : ""}
                    </option>
                  ))}
                </select>
                <ChevronDown
                  className="pointer-events-none -ml-4 h-3.5 w-3.5 text-muted"
                  strokeWidth={1.75}
                />
              </div>

              {/* Model Selector (General Chat) */}
              <div className="relative flex items-center rounded-lg border border-border-subtle bg-canvas px-2.5">
                <select
                  aria-label="Select Model"
                  value={selectedModel}
                  onChange={(e) => setSelectedModel(e.target.value)}
                  disabled={sending || Boolean(activeAgent)}
                  title={
                    activeAgent
                      ? "Agent configuration controls its own model"
                      : "Override model for General Chat"
                  }
                  className="h-8 appearance-none bg-transparent pr-5 font-mono text-[11px] text-secondary outline-none disabled:opacity-50"
                >
                  <option value="" className="bg-surface text-primary">
                    Auto ({models?.primary ?? "primary"})
                  </option>
                  {modelChoices.map((m) => (
                    <option
                      key={m}
                      value={m}
                      className="bg-surface text-primary"
                    >
                      {m}
                    </option>
                  ))}
                </select>
                <ChevronDown
                  className="pointer-events-none -ml-4 h-3.5 w-3.5 text-muted"
                  strokeWidth={1.75}
                />
              </div>
            </div>

            <button
              type="button"
              onClick={() => void submitPrompt(draft)}
              disabled={sending || !draft.trim()}
              className="inline-flex h-8 items-center gap-1.5 rounded-lg bg-mint px-3 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
            >
              <ArrowUp className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{sending ? "Running…" : "Send"}</span>
            </button>
          </div>
        </div>
      </div>

      {/* Lightbox Modal */}
      {previewImage && (
        <div
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-6"
          onClick={() => setPreviewImage(null)}
        >
          <div
            className="max-h-full max-w-4xl overflow-hidden rounded-xl border border-border-strong bg-surface"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-4 border-b border-border-subtle px-4 py-3">
              <span className="truncate text-xs font-medium text-primary">
                {previewImage.title}
              </span>
              <button
                type="button"
                onClick={() => setPreviewImage(null)}
                className="rounded-lg p-1 text-secondary hover:bg-surface-elevated hover:text-primary"
              >
                <X className="h-4 w-4" strokeWidth={1.75} />
              </button>
            </div>
            <div className="flex items-center justify-center bg-canvas p-4">
              <img
                src={previewImage.url}
                alt={previewImage.title}
                className="max-h-[75vh] object-contain"
              />
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
