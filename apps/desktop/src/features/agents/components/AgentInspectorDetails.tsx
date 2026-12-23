import { collapseHomePath } from "../../../lib/format";
import { Copy, FileText } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Button, ControlRow, Section, StatusPill } from "../../../components/ui";
import { formatUsd } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import type { AgentSummary, McpServerSummary, MemoryEntry, Project } from "../../../types";
import { isTauriRuntime, listMcpServers } from "../api";
import { agentModelOrRuntime, chipClass, formatLabel } from "./AgentIdentity";

type Copy = (text: string, label: string) => Promise<void>;

function Metric({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="min-w-0 space-y-1.5 p-3">
      <dt className="text-[11px] text-muted">{label}</dt>
      <dd className="text-xs wrap-anywhere text-primary">{children}</dd>
    </div>
  );
}

export function AgentSpecifications({ agent, projects, copy }: { agent: AgentSummary; projects: Project[]; copy: Copy }) {
  const external = agent.archetype === "external";
  const model = agentModelOrRuntime(agent);
  const project = external && projects.find((item) => item.id === agent.projectId);
  const workspace = agent.workspacePath ?? (project ? project.rootPath : null);
  const workspaceAccess = agent.workspaceAccess ?? (project ? project.defaultAccess : null);
  const accessLabels = { read_only: "Read-only", worktree: "Worktree", direct: "Direct access" };
  const policy = workspaceAccess && accessLabels[workspaceAccess];
  const limit = external ? agent.timeoutMins : agent.maxDurationMins;

  const limits = [
    agent.tier && formatLabel(agent.tier),
    limit == null ? null : `${limit}m`,
    external && agent.maxConcurrentRuns != null ? `${agent.maxConcurrentRuns}×` : null,
    !external && agent.maxToolCalls != null ? `${agent.maxToolCalls} calls` : null,
    !external && agent.executionBudgetUsd != null ? formatUsd(agent.executionBudgetUsd) : null,
  ].filter(Boolean);

  return (
    <Section eyebrow="Specifications">
      <dl className="agents-metrics grid grid-cols-2">
        <Metric label={external ? "Runtime / Adapter" : "Model"}>
          {model ? <span title={model.title} className="font-mono text-mint">{model.label}</span> : "Default"}
          {agent.promptEnhancerModel && <span title={agent.promptEnhancerModel} className="mt-1 block text-[11px] text-muted">
            Enhancer · {agent.promptEnhancerModel.replace(/^[^/]+\//, "")}
          </span>}
        </Metric>
        <Metric label="Access / Policy">
          {external
            ? <StatusPill label={policy ?? (agent.executionRuntime === "docker_sandbox" ? "Sandbox" : "Default")} />
            : <StatusPill label={agent.autonomy ? formatLabel(agent.autonomy) : "Default"} />}
        </Metric>
        {external && (
          <Metric label="Workspace">
            {workspace ? <span className="flex items-start gap-1.5">
              <span className="min-w-0 flex-1 font-mono" title={workspace}>{collapseHomePath(workspace)}</span>
              <button type="button" title="Copy workspace path" aria-label="Copy workspace path"
                className="flex size-6 shrink-0 items-center justify-center rounded-md text-muted hover:bg-surface-elevated hover:text-primary"
                onClick={() => void copy(workspace, "Workspace path")}>
                <Copy className="size-3.5" strokeWidth={1.75} />
              </button>
            </span> : <span className="text-secondary">No workspace linked</span>}
          </Metric>
        )}
        <Metric label="Limits / Tier">
          <span className="font-mono">{limits.length ? limits.join(" · ") : "Default"}</span>
        </Metric>
      </dl>
    </Section>
  );
}

export function AgentRouting({ agent, onFilter }: { agent: AgentSummary; onFilter: (tag: string) => void }) {
  return (
    <Section eyebrow="Routing & capabilities">
      <ControlRow label="Auto-routing" className="px-3! py-2.5!">
        <StatusPill label={agent.autoRouteEnabled ? "Included" : "Manual only"}
          tone={agent.autoRouteEnabled ? "mint" : "neutral"} dot />
      </ControlRow>
      <div className="space-y-2.5 p-3">
        <div>
          <p className="mb-1.5 text-[11px] text-muted">Routing tags</p>
          {agent.routingTags.length ? <div className="flex flex-wrap gap-1.5">
            {agent.routingTags.map((tag) => (
              <button key={tag} type="button" className={`${chipClass} wrap-anywhere hover:border-mint/40 hover:text-mint`}
                title={`Filter agents by ${redactSecrets(tag)}`} onClick={() => onFilter(tag)}>
                {redactSecrets(tag)}
              </button>
            ))}
          </div> : <p className="text-xs text-muted">Add routing tags in Edit</p>}
        </div>
        <div>
          <p className="mb-1.5 text-[11px] text-muted">Capabilities</p>
          {agent.capabilities.length ? <div className="flex flex-wrap gap-1.5">
            {agent.capabilities.map((capability) => (
              <button key={capability} type="button" className={`${chipClass} wrap-anywhere hover:border-mint/40 hover:text-mint`}
                title={`Filter agents by ${redactSecrets(capability)}`} onClick={() => onFilter(capability)}>
                {redactSecrets(capability)}
              </button>
            ))}
          </div> : <p className="text-xs text-muted">None configured</p>}
        </div>
      </div>
    </Section>
  );
}

export function AgentResources({ agent, memories, refreshVersion }: {
  agent: AgentSummary;
  memories: MemoryEntry[];
  refreshVersion: number;
}) {
  const [servers, setServers] = useState<McpServerSummary[]>([]);
  const hasServers = agent.mcpServers.length > 0;

  useEffect(() => {
    if (!hasServers || !isTauriRuntime()) return;
    let current = true;
    void listMcpServers().then(
      (items) => { if (current) setServers(items); },
      () => { if (current) setServers([]); },
    );
    return () => { current = false; };
  }, [hasServers, refreshVersion]);

  return (
    <Section eyebrow="Tools & memory">
      <div className="space-y-2.5 p-3">
        <div>
          <p className="mb-1.5 text-[11px] text-muted">Connected MCP</p>
          {hasServers ? <div className="flex flex-wrap gap-1.5">
            {agent.mcpServers.map((id) => {
              const server = servers.find((item) => item.id === id);
              const status = server ? formatLabel(server.status) : "Status unavailable";
              return (
                <span key={id} className={chipClass} title={status}>
                  <span aria-label={status} role="img" className={`size-1.5 shrink-0 rounded-full ${server?.status === "connected" ? "bg-mint" : server?.status === "reauth_required" ? "bg-amber" : "bg-secondary"}`} />
                  <span className="wrap-anywhere">{server?.label ?? id}</span>
                </span>
              );
            })}
          </div> : <p className="text-xs text-muted">No MCP servers attached</p>}
        </div>
        <div>
          <p className="mb-1.5 text-[11px] text-muted">Brain context</p>
          {agent.brain.length ? <ul className="space-y-1">
            {agent.brain.map((doc) => (
              <li key={doc} title={doc} className="flex items-start gap-1.5 text-xs text-secondary">
                <FileText className="mt-0.5 size-3 shrink-0 text-muted" strokeWidth={1.75} />
                <span className="wrap-anywhere">{memories.find((entry) => entry.path === doc)?.title ?? collapseHomePath(doc)}</span>
              </li>
            ))}
          </ul> : <p className="text-xs text-muted">No Brain documents attached</p>}
        </div>
      </div>
    </Section>
  );
}

export function AgentPrompt({ heading, prompt, copy }: { heading: string; prompt: string; copy: Copy }) {
  const [expanded, setExpanded] = useState(false);
  const text = redactSecrets(prompt);
  const canExpand = text.length > 240 || text.split("\n").length > 6;
  return (
    <Section eyebrow={heading} variant="bare">
      <div className="rounded-lg border border-border-subtle bg-surface-recessed">
        {text && <div className="flex justify-end px-2 pt-2">
          <Button variant="compact" aria-label={`Copy ${heading.toLowerCase()}`} title={`Copy ${heading.toLowerCase()}`}
            onClick={() => void copy(text, heading)}>
            <Copy className="size-3" strokeWidth={1.75} />
          </Button>
        </div>}
        <pre className={`overflow-y-auto p-3 font-mono text-[11px] leading-relaxed wrap-anywhere whitespace-pre-wrap text-secondary transition-[max-height] duration-200 ease-tactile ${expanded ? "max-h-96" : "max-h-36"}`}>
          {text || "No prompt configured"}
        </pre>
        {canExpand && <div className="border-t border-border-subtle px-3 py-1.5">
          <button type="button" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}
            className="rounded-sm text-[11px] font-medium text-secondary hover:text-mint">
            {expanded ? "Collapse" : "Expand"}
          </button>
        </div>}
      </div>
    </Section>
  );
}
