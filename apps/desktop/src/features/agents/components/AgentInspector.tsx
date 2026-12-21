import { Copy, FolderOpen, MessageSquare, MoreHorizontal, PanelRight, Pencil, Trash2, X } from "lucide-react";
import { useState } from "react";
import type { AgentSummary } from "../../../types";
import { useToast } from "../../../app/ToastProvider";
import { Button, EmptyState, Switch } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import { formatAgentDisplayName } from "../../chat/chat";
import { isTauriRuntime, openConfigDir } from "../api";
import type { AgentsModel } from "../hooks/useAgents";
import { AgentDisclosure } from "./AgentDisclosure";
import { AgentIcon as LegacyAgentIcon, archetypeLabels, shortenHomePath } from "./AgentIdentity";
import { AgentIcon } from "./AgentIcon";
import { AgentPrompt, AgentResources, AgentRouting, AgentSpecifications } from "./AgentInspectorDetails";

export function AgentInspector({ model, agent = model.activeSelection, onClose }: {
  model: AgentsModel;
  agent?: AgentSummary | null;
  onClose?: () => void;
}) {
  const { copy } = model;
  const [confirmDelete, setConfirmDelete] = useState(false);
  const toast = useToast();

  async function openFolder() {
    try {
      await openConfigDir();
    } catch (reason) {
      toast.error(String(reason));
    }
  }

  return (
    <aside id="agents-inspector" aria-label="Agent inspector" className={`flex min-h-0 min-w-0 flex-col ${onClose
      ? "agents-overlay-panel agents-inspector-drawer h-full w-[380px] max-w-[92vw] border-l border-border-subtle"
      : "agents-inspector bg-canvas"}`}>
      {!agent ? (
        <div className="m-4"><EmptyState icon={PanelRight} title="Agent inspector" description="Select an agent to inspect its configuration." /></div>
      ) : <>
        <header className={`relative z-20 shrink-0 space-y-3 border-b border-border-subtle p-4 ${onClose ? "" : "bg-canvas"}`}>
          <div className="flex items-start gap-3">
            {onClose
              ? <AgentIcon archetype={agent.archetype} icon={agent.icon} />
              : <LegacyAgentIcon archetype={agent.archetype} />}
            <div className="min-w-0 flex-1">
              <h2 className="text-sm font-semibold leading-tight wrap-anywhere text-primary">{formatAgentDisplayName(agent.name)}</h2>
              <p className="mt-1 flex flex-wrap items-baseline gap-x-1.5 gap-y-0.5 text-[11px] leading-tight text-secondary">
                <span className="font-mono wrap-anywhere text-muted">@{agent.name}</span>
                <span>{archetypeLabels[agent.archetype]} Agent</span>
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-2">
              <Switch checked={agent.enabled} label={`Enable ${formatAgentDisplayName(agent.name)}`} hideLabel
                disabled={model.toggling || model.deleting || !isTauriRuntime()}
                onChange={(next) => void model.handleToggleEnabled(agent, next)} />
              <AgentDisclosure key={agent.name} label="Agent actions" className="w-48 p-1"
                trigger={<MoreHorizontal className="size-4" strokeWidth={1.75} />}>
                {(close) => <>
                  <button type="button" title={agent.sourcePath} disabled={!agent.sourcePath}
                    className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs text-secondary hover:bg-surface-elevated hover:text-primary disabled:opacity-50"
                    onClick={() => { close(); void copy(agent.sourcePath, "File path"); }}>
                    <Copy className="size-3.5" strokeWidth={1.75} />
                    Copy file path
                  </button>
                  {agent.sourcePath && <p title={agent.sourcePath} className="truncate px-2.5 pb-1.5 font-mono text-[10px] text-muted">
                    {shortenHomePath(agent.sourcePath)}
                  </p>}
                  <button type="button" disabled={!isTauriRuntime()}
                    className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs text-secondary hover:bg-surface-elevated hover:text-primary disabled:opacity-50"
                    onClick={() => { close(); void openFolder(); }}>
                    <FolderOpen className="size-3.5" strokeWidth={1.75} />
                    Open configuration folder
                  </button>
                  {onClose && (
                    <button type="button" disabled={model.toggling || model.deleting || !isTauriRuntime()}
                      className="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-xs text-danger hover:bg-danger-bg disabled:opacity-50"
                      onClick={() => { close(); setConfirmDelete(true); }}>
                      <Trash2 className="size-3.5" strokeWidth={1.75} /> Delete
                    </button>
                  )}
                </>}
              </AgentDisclosure>
              {onClose && (
                <Button variant="secondary" aria-label="Close agent inspector" onClick={onClose}>
                  <X className="size-4" strokeWidth={1.75} />
                </Button>
              )}
            </div>
          </div>
          {agent.description && <p className="line-clamp-2 text-[13px] leading-relaxed wrap-anywhere text-secondary" title={redactSecrets(agent.description)}>
            {redactSecrets(agent.description)}
          </p>}
        </header>
        <div key={agent.name} className="agents-inspector-body min-h-0 min-w-0 flex-1 space-y-4 overflow-y-auto p-4">
          <AgentSpecifications agent={agent} projects={model.projects} copy={copy} />
          <AgentRouting agent={agent} onFilter={(tag) => {
            model.setTab("My Agents");
            model.setTypeFilter("all");
            model.setSearch(tag);
            onClose?.();
          }} />
          <AgentResources agent={agent} memories={model.memories} refreshVersion={model.refreshVersion} />
          <AgentPrompt heading="System prompt" prompt={agent.systemPrompt} copy={copy} />
          {agent.stylePrompt && <AgentPrompt heading="Style prompt" prompt={agent.stylePrompt} copy={copy} />}
        </div>
        <footer className={`relative z-10 shrink-0 border-t border-border-subtle p-4 ${onClose ? "" : "bg-canvas"}`}>
          {onClose && model.error && <p role="alert" className="mb-2 text-xs wrap-anywhere text-danger">{model.error}</p>}
          {onClose && confirmDelete ? (
            <div className="space-y-2">
              <p className="text-xs text-secondary">Delete @{agent.name} and its local configuration?</p>
              <div className="flex justify-end gap-2">
                <Button variant="secondary" disabled={model.deleting} onClick={() => setConfirmDelete(false)}>Cancel</Button>
                <button type="button" disabled={model.deleting || model.toggling}
                  className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs font-medium text-danger hover:border-danger disabled:opacity-50"
                  onClick={async () => { if (await model.handleDelete(agent)) onClose(); }}>
                  {model.deleting ? "Deleting…" : "Delete agent"}
                </button>
              </div>
            </div>
          ) : (
            <div className="grid grid-cols-[minmax(0,1fr)_auto] gap-2 [&>button]:justify-center">
              <Button variant="primary" onClick={() => model.onChatWithAgent(agent.name)}>
                <MessageSquare className="size-3.5" strokeWidth={1.75} /> Test in Chat
              </Button>
              <Button variant="secondary" onClick={() => model.openEditWizard(agent)}>
                <Pencil className="size-3.5" strokeWidth={1.75} /> Edit
              </Button>
            </div>
          )}
        </footer>
      </>}
    </aside>
  );
}
