import { Edit3, MessageSquare } from "lucide-react";
import { InspectorPanel, ToggleSwitch } from "../../../components/ui";
import { formatUsd } from "../../../lib/format";
import { type AgentsModel } from "../hooks/useAgents";

export function AgentInspector({ model }: { model: AgentsModel }) {
  const {
    onChatWithAgent, toggling, activeSelection, openEditWizard,
    handleToggleEnabled,
  } = model;
  return (
    <InspectorPanel
      title={activeSelection ? `@${activeSelection.name}` : "Agent Inspector"}
      subtitle={
        activeSelection
          ? `${activeSelection.archetype} agent`
          : "Select an agent"
      }
      headerActions={
        activeSelection && (
          <ToggleSwitch
            checked={activeSelection.enabled}
            disabled={toggling}
            label="Toggle agent enabled"
            onChange={(next) => void handleToggleEnabled(activeSelection, next)}
            className="[&>span:last-child]:sr-only"
          />
        )
      }
      footer={
        activeSelection && (
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => onChatWithAgent(activeSelection.name)}
              className="inline-flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-mint px-3 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90"
            >
              <MessageSquare className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Test in Chat</span>
            </button>
            <button
              type="button"
              onClick={() => openEditWizard(activeSelection)}
              className="inline-flex items-center justify-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated"
            >
              <Edit3 className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Edit</span>
            </button>
          </div>
        )
      }
    >
      {!activeSelection ? (
        <p className="text-[13px] text-secondary">
          Select an agent row to inspect its configuration, Brain context, and
          system prompt.
        </p>
      ) : (
        <div className="space-y-5 text-[13px]">
          <p className="leading-relaxed text-secondary">
            {activeSelection.description || "No description provided."}
          </p>

          <dl className="space-y-2.5 rounded-xl border border-border-subtle bg-canvas p-3.5 text-xs">
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Type</dt>
              <dd className="capitalize text-primary">
                {activeSelection.archetype}
              </dd>
            </div>
            <div className="flex items-center justify-between gap-2">
              <dt className="text-muted">Tier</dt>
              <dd className="font-mono text-primary">
                {activeSelection.tier ?? "primary"}
              </dd>
            </div>
            {activeSelection.promptEnhancerModel && (
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Enhancer</dt>
                <dd className="truncate font-mono text-primary">
                  {activeSelection.promptEnhancerModel}
                </dd>
              </div>
            )}
            {(activeSelection.imageModel || activeSelection.model) && (
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Model</dt>
                <dd className="truncate font-mono text-mint">
                  {activeSelection.imageModel ?? activeSelection.model}
                </dd>
              </div>
            )}
            {activeSelection.autonomy && (
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Autonomy</dt>
                <dd className="capitalize text-primary">
                  {activeSelection.autonomy}
                </dd>
              </div>
            )}
            {activeSelection.preferredCurrency && (
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Currency</dt>
                <dd className="font-mono text-primary">
                  {activeSelection.preferredCurrency}
                </dd>
              </div>
            )}
            {activeSelection.maxToolCalls !== null && (
              <div className="flex items-center justify-between gap-2">
                <dt className="text-muted">Limits</dt>
                <dd className="font-mono text-secondary">
                  {activeSelection.maxToolCalls} calls · {formatUsd(activeSelection.executionBudgetUsd ?? 0.25, 2)}
                </dd>
              </div>
            )}
            {activeSelection.adapter && (
              <>
                <div className="flex items-center justify-between gap-2">
                  <dt className="text-muted">Adapter</dt>
                  <dd className="font-mono text-mint">
                    {activeSelection.adapter} ({activeSelection.executionRuntime ?? "local"})
                  </dd>
                </div>
                <div className="flex items-center justify-between gap-2">
                  <dt className="text-muted">Workspace Access</dt>
                  <dd className="font-mono text-primary">
                    {activeSelection.workspaceAccess ?? "read_only"}
                  </dd>
                </div>
                {activeSelection.workspacePath && (
                  <div className="flex items-center justify-between gap-2">
                    <dt className="text-muted">Workspace</dt>
                    <dd className="truncate font-mono text-secondary">
                      {activeSelection.workspacePath}
                    </dd>
                  </div>
                )}
                <div className="flex items-center justify-between gap-2">
                  <dt className="text-muted">Timeout / Conc.</dt>
                  <dd className="font-mono text-secondary">
                    {activeSelection.timeoutMins ?? 30}m · {activeSelection.maxConcurrentRuns ?? 1}x
                  </dd>
                </div>
              </>
            )}
          </dl>

          {activeSelection.mcpServers.length > 0 && (
            <div>
              <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">
                Connected MCP
              </div>
              <div className="flex flex-wrap gap-1.5">
                {activeSelection.mcpServers.map((srv) => (
                  <span
                    key={srv}
                    className="rounded-full border border-mint/30 bg-mint-bg px-2.5 py-0.5 font-mono text-[11px] text-mint"
                  >
                    {srv}
                  </span>
                ))}
              </div>
            </div>
          )}

          <div>
            <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">
              Brain Context
            </div>
            {activeSelection.brain.length === 0 ? (
              <p className="text-xs text-muted">No attached Brain docs.</p>
            ) : (
              <div className="flex flex-wrap gap-1.5">
                {activeSelection.brain.map((doc) => (
                  <span
                    key={doc}
                    className="rounded-full border border-border-subtle bg-canvas px-2.5 py-0.5 font-mono text-[11px] text-secondary"
                  >
                    {doc}
                  </span>
                ))}
              </div>
            )}
          </div>

          {activeSelection.stylePrompt && (
            <div>
              <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
                Style Prompt
              </div>
              <p className="rounded-lg border border-border-subtle bg-canvas p-3 text-xs leading-relaxed text-secondary">
                {activeSelection.stylePrompt}
              </p>
            </div>
          )}

          <div>
            <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
              System Prompt
            </div>
            <pre className="max-h-44 overflow-y-auto whitespace-pre-wrap rounded-lg border border-border-subtle bg-canvas p-3 font-mono text-[11px] leading-relaxed text-secondary">
              {activeSelection.systemPrompt || "(empty)"}
            </pre>
          </div>

          <div className="truncate font-mono text-[11px] text-muted">
            {activeSelection.sourcePath}
          </div>
        </div>
      )}
    </InspectorPanel>
  );
}
