import { useEffect, useRef, useState } from "react";
import {
  Bot,
  Cpu,
  Menu,
  PanelLeft,
  Plus,
  Shield,
  SlidersHorizontal,
  Sparkles,
} from "lucide-react";
import {
  ControlRow,
  Keycap,
  Select,
  type SelectOption,
  Switch,
} from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import type { ChatViewProps } from "../chat";
import type { ChatModel } from "../hooks/useChat";

function splitModelId(id: string): { label: string; description?: string } {
  const slash = id.indexOf("/");
  if (slash > 0 && slash < id.length - 1) {
    return {
      label: id.slice(slash + 1),
      description: id,
    };
  }
  return { label: id };
}

export function ChatHeader({
  model,
  sidebarOpen,
  onToggleSidebar,
  runtimeOnline,
  onOpenSettings,
}: Pick<
  ChatViewProps,
  "sidebarOpen" | "onToggleSidebar" | "runtimeOnline" | "onOpenSettings"
> & { model: ChatModel }) {
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const menuButtonRef = useRef<HTMLButtonElement>(null);
  const {
    temporaryChat,
    handleToggleTemporary,
    sending,
    handleNewChat,
    threads,
    conversationId,
    messages,
    handleSwitchThread,
    selectedAgent,
    onSelectAgent,
    enabledAgents,
    activeAgent,
    selectedModel,
    setSelectedModel,
    modelChoices,
    models,
    routing,
    localOnlyActive,
    headerImageModel,
    autoRoute,
    setAutoRoute,
  } = model;

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      const target = event.target as Element | null;
      if (target?.closest?.("[data-nexus-portal]")) return;
      if (!containerRef.current?.contains(target)) setOpen(false);
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") {
        event.preventDefault();
        setOpen(false);
        menuButtonRef.current?.focus();
      }
    }
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const autoModel = localOnlyActive
    ? routing?.localInference ?? "ollama/llama3.2"
    : models?.primary ?? "primary";
  const resolvedModel = activeAgent
    ? headerImageModel ?? activeAgent.model ?? autoModel
    : selectedModel || autoModel;
  const history = [
    ...(!temporaryChat && messages.length ? [{ id: conversationId, messages }] : []),
    ...threads.filter((thread) => thread.id !== conversationId),
  ];

  const agentOptions: SelectOption[] = [
    {
      value: "",
      label: "Auto (Smart routing)",
      description: "Route by prompt intent",
      icon: <Sparkles className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />,
    },
    ...enabledAgents.map((agent) => ({
      value: agent.name,
      label: agent.name,
      description: agent.archetype,
      dot: "mint" as const,
      icon: <Bot className="h-3.5 w-3.5" strokeWidth={1.75} />,
    })),
  ];

  const modelOptions: SelectOption[] = [
    {
      value: "",
      label: "Auto",
      description: autoModel,
      badge: localOnlyActive ? "local" : "auto",
      icon: <Cpu className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />,
    },
    ...modelChoices.map((choice) => {
      const parts = splitModelId(choice);
      return {
        value: choice,
        label: parts.label,
        description: parts.description,
        mono: true,
      };
    }),
  ];

  return (
    <header className="relative z-20 flex h-[48px] shrink-0 items-center justify-between bg-canvas px-4">
      <button
        type="button"
        aria-label="Toggle sidebar"
        aria-controls="app-sidebar"
        aria-expanded={sidebarOpen}
        onClick={onToggleSidebar}
        className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
      >
        <PanelLeft className="h-4 w-4" strokeWidth={1.75} />
      </button>

      <div ref={containerRef} className="relative">
        <button
          ref={menuButtonRef}
          type="button"
          aria-label="Chat options"
          aria-haspopup="dialog"
          aria-expanded={open}
          aria-controls="chat-options"
          onClick={() => setOpen(!open)}
          className={`relative flex h-8 w-8 items-center justify-center rounded-lg transition-colors ${
            open
              ? "bg-surface-elevated text-primary"
              : "text-secondary hover:bg-surface-elevated hover:text-primary"
          }`}
        >
          <Menu className="h-4 w-4" strokeWidth={1.75} />
          {temporaryChat && (
            <span className="absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full bg-amber" />
          )}
        </button>

        {open && (
          <div
            id="chat-options"
            role="dialog"
            aria-label="Chat options"
            className="popover-surface absolute right-0 top-full mt-2 flex max-h-[calc(100vh-64px)] w-[316px] max-w-[calc(100vw-32px)] flex-col overflow-hidden rounded-2xl border border-border-subtle"
          >
            {/* Zone 1: Header Action Zone */}
            <div className="border-b border-border-subtle p-2.5">
              <button
                type="button"
                disabled={sending}
                onClick={() => {
                  handleNewChat();
                  setOpen(false);
                }}
                className="flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
              >
                <span className="flex items-center gap-2">
                  <Plus className="h-4 w-4 text-mint" strokeWidth={1.75} />
                  <span>New conversation</span>
                </span>
                <Keycap>⌘N</Keycap>
              </button>

              {history.length > 0 && (
                <div className="mt-2 border-t border-border-subtle pt-2">
                  <div className="px-2.5 pb-1 text-[10px] font-semibold uppercase tracking-[0.08em] text-muted">
                    Recent
                  </div>
                  <div className="max-h-28 space-y-0.5 overflow-y-auto">
                    {history.map((thread) => {
                      const isCurrent = thread.id === conversationId;
                      return (
                        <button
                          key={thread.id}
                          type="button"
                          disabled={sending}
                          aria-current={isCurrent ? "true" : undefined}
                          onClick={() => {
                            handleSwitchThread(thread.id);
                            setOpen(false);
                          }}
                          className={`relative flex w-full items-center gap-2 truncate rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors disabled:opacity-50 ${
                            isCurrent
                              ? "bg-mint-bg text-primary"
                              : "text-secondary hover:bg-surface-elevated hover:text-primary"
                          }`}
                        >
                          {isCurrent && (
                            <span
                              aria-hidden="true"
                              className="h-1.5 w-1.5 shrink-0 rounded-full bg-mint"
                            />
                          )}
                          <span className="truncate">
                            {redactSecrets(
                              thread.messages.find((m) => m.role === "user")
                                ?.content ?? "Conversation",
                            )}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>

            {/* Zone 2: SESSION & ROUTING */}
            <div className="space-y-3.5 overflow-y-auto p-3.5">
              <div className="px-0.5 text-[10.5px] font-semibold uppercase tracking-[0.08em] text-muted">
                Session &amp; Routing
              </div>

              <div className="space-y-2.5">
                <ControlRow
                  compact
                  label="Temporary Chat"
                  description="Starts a new chat; memory and history off"
                  indicator={
                    temporaryChat ? (
                      <span
                        aria-hidden="true"
                        className="h-1.5 w-1.5 shrink-0 rounded-full bg-amber"
                      />
                    ) : undefined
                  }
                >
                  <Switch
                    checked={temporaryChat}
                    onChange={handleToggleTemporary}
                    disabled={sending}
                    label="Temporary Chat"
                    hideLabel
                  />
                </ControlRow>

                <ControlRow
                  compact
                  label="Auto-route agents"
                  description="Select best agent automatically"
                >
                  <Switch
                    checked={autoRoute}
                    onChange={(next) => {
                      setAutoRoute(next);
                      if (next && selectedAgent) onSelectAgent(null);
                    }}
                    disabled={sending}
                    label="Auto-route agents"
                    hideLabel
                  />
                </ControlRow>
              </div>

              <div className="space-y-2.5 border-t border-border-subtle pt-3">
                {!autoRoute && (
                  <div className="space-y-1">
                    <label
                      htmlFor="chat-agent-select"
                      className="block text-[11px] font-medium text-secondary"
                    >
                      Agent
                    </label>
                    <Select
                      id="chat-agent-select"
                      ariaLabel="Select Agent"
                      size="sm"
                      value={selectedAgent ?? ""}
                      disabled={sending}
                      onChange={(val) => onSelectAgent(val || null)}
                      options={agentOptions}
                    />
                  </div>
                )}

                <div className="space-y-1">
                  <label
                    htmlFor="chat-model-select"
                    className="block text-[11px] font-medium text-secondary"
                  >
                    Model
                  </label>
                  <Select
                    id="chat-model-select"
                    ariaLabel="Select Model"
                    size="sm"
                    value={selectedModel}
                    disabled={sending || Boolean(activeAgent)}
                    title={
                      activeAgent
                        ? "Agent configuration controls its own model"
                        : "Override model for General Chat"
                    }
                    onChange={setSelectedModel}
                    options={modelOptions}
                  />
                </div>
              </div>

              <div className="min-w-0 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 py-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[10px] font-semibold uppercase tracking-[0.06em] text-muted">
                    Active route
                  </span>
                  <span className="rounded bg-surface-elevated px-1.5 py-0.5 text-[10px] capitalize text-secondary">
                    {activeAgent?.archetype ?? "General"}
                  </span>
                </div>
                <div
                  className="mt-1 truncate text-xs font-medium text-primary"
                  title={`${activeAgent?.name ?? "Default / Auto"} · ${activeAgent?.archetype ?? "General"}`}
                >
                  {activeAgent?.name ?? "Default / Auto"}
                </div>
                <div
                  className="mt-0.5 truncate font-mono text-[10.5px] text-muted"
                  title={resolvedModel}
                >
                  {resolvedModel}
                </div>
              </div>
            </div>

            {/* Zone 3: Recessed Runtime Footer */}
            <div className="space-y-2.5 border-t border-border-subtle bg-surface-recessed px-3.5 py-3">
              <div className="flex items-center justify-between gap-2 text-[11px]">
                <span className="flex min-w-0 items-center gap-2 text-secondary">
                  <span
                    className={`h-2 w-2 shrink-0 rounded-full ${
                      runtimeOnline ? "nexus-orb-glow bg-mint" : "bg-danger"
                    }`}
                  />
                  <span className="truncate font-medium text-primary">
                    Local Runtime · {runtimeOnline ? "Running" : "Offline"}
                  </span>
                </span>
                <span
                  className={`shrink-0 rounded-full border px-2 py-0.5 text-[10px] font-medium ${
                    localOnlyActive
                      ? "border-mint/30 bg-mint-bg text-mint"
                      : "border-border-subtle bg-surface text-secondary"
                  }`}
                >
                  {localOnlyActive ? "Local-only" : "Cloud + Local"}
                </span>
              </div>

              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => {
                    onOpenSettings("models");
                    setOpen(false);
                  }}
                  className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-subtle bg-surface/60 px-2.5 py-1.5 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:bg-surface-elevated hover:text-primary"
                >
                  <SlidersHorizontal className="h-3.5 w-3.5" strokeWidth={1.75} />
                  <span>Models</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    onOpenSettings("privacy");
                    setOpen(false);
                  }}
                  className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg border border-border-subtle bg-surface/60 px-2.5 py-1.5 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:bg-surface-elevated hover:text-primary"
                >
                  <Shield className="h-3.5 w-3.5" strokeWidth={1.75} />
                  <span>Privacy</span>
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </header>
  );
}
