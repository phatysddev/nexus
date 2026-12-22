import type { AgentArchetype, AgentDraftSuggestion, AgentSummary, SaveAgentInput } from "../../types/agent";
import type { ProvidersStatus } from "../../types";
import { formatAgentDisplayName } from "../chat/chat";
import type { AgentTemplate } from "./templates";

export const kindOptions = [
  { value: "native", label: "Native" },
  { value: "external", label: "External" },
  { value: "generative", label: "Generative" },
] as const;
export const kindDescriptions = {
  native: "Chat and MCP tools for specialized workflows.",
  external: "Run a coding CLI in a registered project.",
  generative: "Generate images and consistent asset variants.",
};

export const studioInput = "w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 py-2 text-[13px] text-primary placeholder:text-muted focus:border-mint/60 focus:outline-none disabled:opacity-50";
export const studioLabel = "block min-w-0 space-y-1.5 text-xs font-medium text-secondary";

export function normalizeAgentSlug(value: string) {
  return value.toLowerCase().trim().replace(/[^a-z0-9]+/g, "-").slice(0, 64).replace(/^-+|-+$/g, "");
}

export function availableSlug(name: string, agents: AgentSummary[]) {
  const used = new Set(agents.map((a) => a.name));
  let candidate = name;
  for (let suffix = 2; used.has(candidate); suffix++) {
    const ending = `-${suffix}`;
    candidate = name.slice(0, 64 - ending.length) + ending;
  }
  return candidate;
}

export function initialStudioForm(agent?: AgentSummary, template?: AgentTemplate): SaveAgentInput {
  if (agent) return { ...agent, displayName: agent.displayName ?? formatAgentDisplayName(agent.name) };
  return {
    name: template?.id ?? "",
    displayName: template?.name ?? "",
    description: template?.description ?? "",
    systemPrompt: "",
    archetype: template?.archetype ?? "native",
    icon: template?.icon,
    autoRouteEnabled: true,
    autonomy: "adaptive",
    temperature: template?.archetype && template.archetype !== "native" ? undefined : 0.3,
    referenceTransferPolicy: "ask",
    ...template?.preset,
  };
}

export function asStudioInput(form: SaveAgentInput, existing: boolean, enabled = true): SaveAgentInput {
  const external = form.archetype === "external";
  const generative = form.archetype === "generative";
  return {
    ...form,
    enabled,
    studio: true,
    createOnly: !existing,
    displayName: form.displayName?.trim(),
    provider: form.archetype === "native" && form.model ? form.model.split("/")[0] : form.provider,
    stylePrompt: generative ? form.stylePrompt : null,
    outputType: generative ? form.outputType ?? "image_generation" : null,
    imageModel: generative ? form.imageModel : null,
    adapter: external ? form.adapter ?? "codex" : null,
    executionRuntime: external ? form.executionRuntime ?? "local" : null,
    projectId: external ? form.projectId : null,
    workspacePath: null,
    workspaceAccess: external ? form.workspaceAccess ?? "read_only" : null,
    remoteServerId: external && form.executionRuntime === "remote" ? form.remoteServerId : null,
  };
}

export function applySuggestion(form: SaveAgentInput, draft: AgentDraftSuggestion, name: string): SaveAgentInput {
  return {
    ...form,
    name,
    displayName: draft.name,
    archetype: draft.kind,
    icon: draft.icon,
    category: draft.category,
    description: draft.description,
    systemPrompt: draft.system_prompt,
    stylePrompt: draft.style_prompt,
    outputType: draft.output_type,
    capabilities: draft.capabilities,
    routingTags: draft.routing_tags,
    routingExamples: draft.routing_examples,
    antiRoutingExamples: draft.anti_routing_examples,
    autonomy: draft.autonomy,
    workspaceAccess: draft.workspace_access,
    workspacePath: null,
    projectId: null,
    toolPermissions: draft.tool_permissions,
    mcpServers: [],
    brain: [],
    referenceTransferPolicy: "ask",
    schedule: null,
  };
}

export function catalogOptions(status: ProvidersStatus | null, images: boolean, selected?: string | null) {
  const configured = status?.providers.flatMap((provider) => !provider.enabled ? [] :
    provider.models.map((model) => model.startsWith(provider.id + "/") ? model : `${provider.id}/${model}`)) ?? [];
  const isImage = (model: string) => /gpt-image|imagen|(?:^|[-/])image(?:[-:]|$)/i.test(model);
  const defaults = images
    ? [status?.routing.imageGen, status?.models.imageGen, status?.models.imageFallback]
    : [status?.models.primary, status?.models.triage, status?.models.fallback, status?.routing.localInference];
  const values = [...new Set([selected, ...defaults, ...configured.filter((value) => isImage(value) === images)])];
  return [{ value: "", label: images ? "Default image model" : "Default chat model" },
    ...values.flatMap((value) => value ? [{ value, label: value }] : [])];
}

export const defaultVariants = { count: 4, fidelity: "balanced", preserve_palette: true, aspect_ratio: "1:1" } as const;
export type { AgentArchetype };
