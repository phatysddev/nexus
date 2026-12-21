import { useEffect, useRef, useState } from "react";
import { Menu, PanelLeft, Plus } from "lucide-react";
import { ToggleSwitch } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import type { ChatViewProps } from "../chat";
import type { ChatModel } from "../hooks/useChat";

export function ChatHeader({
  model, sidebarOpen, onToggleSidebar, runtimeOnline, onOpenSettings,
}: Pick<ChatViewProps, "sidebarOpen" | "onToggleSidebar" | "runtimeOnline" | "onOpenSettings"> & { model: ChatModel }) {
  const [open, setOpen] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);
  const menuButtonRef = useRef<HTMLButtonElement>(null);
  const {
    temporaryChat, handleToggleTemporary, sending, handleNewChat, threads,
    conversationId, messages, handleSwitchThread, selectedAgent, onSelectAgent,
    enabledAgents, activeAgent, selectedModel, setSelectedModel, modelChoices,
    models, routing, localOnlyActive, headerImageModel, autoRoute, setAutoRoute,
  } = model;

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      if (!containerRef.current?.contains(event.target as Node)) setOpen(false);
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
  const fieldClass = "mt-1 w-full rounded-lg border border-border-subtle bg-surface px-2.5 py-2 text-xs text-primary disabled:opacity-50";

  return (
    <header className="relative z-20 flex h-[48px] shrink-0 items-center justify-between bg-canvas px-4">
      <button type="button" aria-label="Toggle sidebar" aria-controls="app-sidebar"
        aria-expanded={sidebarOpen} onClick={onToggleSidebar}
        className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary hover:bg-surface-elevated hover:text-primary">
        <PanelLeft className="h-4 w-4" strokeWidth={1.75} />
      </button>
      <div ref={containerRef} className="relative">
        <button ref={menuButtonRef} type="button" aria-label="Chat options" aria-haspopup="dialog"
          aria-expanded={open} aria-controls="chat-options" onClick={() => setOpen(!open)}
          className="relative flex h-8 w-8 items-center justify-center rounded-lg text-secondary hover:bg-surface-elevated hover:text-primary">
          <Menu className="h-4 w-4" strokeWidth={1.75} />
          {temporaryChat && <span className="absolute right-1 top-1 h-1.5 w-1.5 rounded-full bg-mint" />}
        </button>
        {open && (
          <div id="chat-options" role="dialog" aria-label="Chat options"
            className="absolute right-0 top-full mt-2 max-h-[calc(100vh-64px)] w-[min(320px,calc(100vw-32px))] overflow-y-auto rounded-xl border border-border-subtle bg-surface-elevated p-3 shadow-xl">
            <button type="button" disabled={sending} onClick={() => { handleNewChat(); setOpen(false); }}
              className="flex w-full items-center gap-2 rounded-lg px-2 py-2 text-left text-xs font-medium text-primary hover:bg-surface disabled:opacity-50">
              <Plus className="h-4 w-4" strokeWidth={1.75} /> New conversation
            </button>
            {history.length > 0 && (
              <div className="mt-2 border-t border-border-subtle pt-3">
                <div className="px-2 text-[11px] font-medium text-muted">Recent conversations · while chat is open</div>
                <div className="mt-1 max-h-32 overflow-y-auto">
                  {history.map((thread) => (
                    <button key={thread.id} type="button" disabled={sending}
                      aria-current={thread.id === conversationId ? "true" : undefined}
                      onClick={() => { handleSwitchThread(thread.id); setOpen(false); }}
                      className="block w-full truncate rounded-lg px-2 py-1.5 text-left text-xs text-secondary hover:bg-surface hover:text-primary disabled:opacity-50">
                      {redactSecrets(thread.messages.find((message) => message.role === "user")?.content ?? "Conversation")}
                    </button>
                  ))}
                </div>
              </div>
            )}
            <div className="mt-2 flex items-center justify-between gap-2 border-t border-border-subtle px-2 pt-3">
              <div>
                <div className="text-xs font-medium text-primary">Temporary Chat</div>
                <div className="mt-0.5 text-[11px] text-muted">Starts a new chat; memory and history off</div>
              </div>
              <ToggleSwitch checked={temporaryChat} onChange={handleToggleTemporary}
                disabled={sending} label="Temporary Chat" className="[&>span:last-child]:sr-only" />
            </div>
            <div className="mt-3 space-y-3 border-t border-border-subtle px-2 pt-3">
              <label className="block text-[11px] text-secondary">
                Agent
                <select aria-label="Select Agent" value={selectedAgent ?? ""} disabled={sending}
                  onChange={(event) => onSelectAgent(event.target.value || null)} className={fieldClass}>
                  <option value="">Auto (Smart routing)</option>
                  {enabledAgents.map((agent) => <option key={agent.name} value={agent.name}>{agent.name} ({agent.archetype})</option>)}
                </select>
              </label>
              <ToggleSwitch checked={autoRoute} onChange={setAutoRoute}
                disabled={sending} label="Auto-route agents" />
              <label className="block text-[11px] text-secondary">
                Model
                <select aria-label="Select Model" value={selectedModel} disabled={sending || Boolean(activeAgent)}
                  title={activeAgent ? "Agent configuration controls its own model" : "Override model for General Chat"}
                  onChange={(event) => setSelectedModel(event.target.value)} className={fieldClass}>
                  <option value="">Auto ({autoModel})</option>
                  {modelChoices.map((choice) => <option key={choice} value={choice}>{choice}</option>)}
                </select>
              </label>
              <div className="min-w-0 text-[11px] text-secondary">
                <div className="text-muted">Active agent</div>
                <div className="mt-1 truncate text-primary" title={`${activeAgent?.name ?? "Default / Auto"} · ${activeAgent?.archetype ?? "General"} · ${resolvedModel}`}>
                  {activeAgent?.name ?? "Default / Auto"} · <span className="capitalize">{activeAgent?.archetype ?? "General"}</span>
                </div>
                <div className="mt-0.5 truncate font-mono text-muted" title={resolvedModel}>{resolvedModel}</div>
              </div>
            </div>
            <div className="mt-3 border-t border-border-subtle px-2 pt-3 text-[11px] text-secondary">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span>Local Runtime: {runtimeOnline ? "Running" : "Offline"}</span>
                <span className="rounded-full border border-border-subtle px-2 py-0.5">{localOnlyActive ? "Local-only" : "Cloud + Local"}</span>
              </div>
              <div className="mt-2 flex gap-3 text-muted">
                <button type="button" onClick={() => onOpenSettings("models")} className="hover:text-primary">Models settings</button>
                <button type="button" onClick={() => onOpenSettings("privacy")} className="hover:text-primary">Privacy settings</button>
              </div>
            </div>
          </div>
        )}
      </div>
    </header>
  );
}
