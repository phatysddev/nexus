import { Bot, ImageIcon, Terminal } from "lucide-react";
import type { AgentArchetype, AgentSummary } from "../../../types";

export const archetypeLabels: Record<AgentArchetype, string> = {
  native: "Native",
  external: "External",
  generative: "Generative",
};

const icons = {
  native: Bot,
  external: Terminal,
  generative: ImageIcon,
};

const iconTones = {
  native: "border-border-subtle bg-mint-bg text-mint",
  external: "border-border-subtle bg-surface-recessed text-primary",
  generative: "border-mint/20 bg-surface-recessed text-mint",
};

export function AgentIcon({ archetype }: { archetype: AgentArchetype }) {
  const Icon = icons[archetype];
  return (
    <span className={`flex size-[36px] shrink-0 items-center justify-center rounded-lg border ${iconTones[archetype]}`}>
      <Icon aria-hidden="true" className="size-[17px]" strokeWidth={1.75} />
    </span>
  );
}

export const chipClass = "inline-flex min-w-0 max-w-full items-center gap-1 rounded-md border border-border-subtle bg-surface-recessed px-1.5 py-0.5 text-[11px] leading-4 text-secondary";

export function formatLabel(value: string) {
  return value.replace(/[_-]+/g, " ").replace(/\b\w/g, (letter) => letter.toUpperCase());
}

export function shortenHomePath(path: string) {
  const home = /^(?:\/(?:Users|home)\/[^/]+|[a-z]:[\\/]Users[\\/][^\\/]+)(?=[\\/]|$)/i;
  const shortened = path.replace(home, "~");
  return shortened === path ? path : shortened.replace(/\\/g, "/");
}

const adapterLabels = { codex: "Codex", claude_code: "Claude Code", antigravity: "Antigravity" };
const runtimeLabels = { local: "Local", remote: "Remote", docker_sandbox: "Sandbox" };

export function agentModelOrRuntime(agent: AgentSummary) {
  if (agent.archetype === "external") {
    const adapter = agent.adapter && adapterLabels[agent.adapter];
    const runtime = agent.executionRuntime && runtimeLabels[agent.executionRuntime];
    const label = [adapter, runtime].filter(Boolean).join(" · ");
    return label ? { label, title: label } : null;
  }
  const model = agent.imageModel || agent.model;
  return model ? { label: model.replace(/^[^/]+\//, ""), title: model } : null;
}
