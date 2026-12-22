import type { AgentArchetype, AgentDraftSuggestion, AgentSummary, SaveAgentInput } from "../../types/agent";
import type { McpServerSummary, ProvidersStatus } from "../../types";
import { formatAgentDisplayName } from "../chat/chat";
import type { AgentTemplate } from "./templates";

export type StudioForm = SaveAgentInput & { imageEnabled: boolean; responseFormat?: string | null };

const adapterIds = ["codex", "claude_code", "antigravity"] as const;

export function inferStudioKind(form: StudioForm): AgentArchetype {
  return form.adapter ? "external" : form.imageEnabled ? "generative" : "native";
}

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

export function withTemplateConnectors(form: StudioForm, template: AgentTemplate, servers: McpServerSummary[]): StudioForm {
  const hints = template.preset.suggestedTools ?? [];
  const aliases = hints.map((hint) => hint === "Calendar" ? "google-calendar" : normalizeAgentSlug(hint));
  const mcpServers = servers.filter((server) => server.enabled && !server.synthetic && server.status === "connected" &&
    (aliases.includes(server.id) || aliases.includes(normalizeAgentSlug(server.label))))
    .map((server) => server.id);
  return {
    ...form, mcpServers,
    toolPermissions: Object.fromEntries(mcpServers.map((id) => [`${id}:*`, "ask"])),
  };
}

export function initialStudioForm(agent?: AgentSummary, template?: AgentTemplate): StudioForm {
  if (agent) return {
    ...agent,
    imageEnabled: agent.archetype === "generative",
    displayName: agent.displayName ?? formatAgentDisplayName(agent.name),
    adapter: agent.archetype === "external" ? agent.adapter ?? "codex" : null,
    outputType: agent.archetype === "generative" ? agent.outputType || "image_generation" : null,
    responseFormat: agent.archetype === "generative" ? null : agent.outputFormat,
    outputFormat: agent.archetype === "generative" ? agent.outputFormat : null,
  };
  const { suggestedTools: _suggestedTools, ...preset } = template?.preset ?? {};
  return {
    name: template?.id ?? "",
    displayName: template?.name ?? "",
    description: template?.description ?? "",
    systemPrompt: "",
    imageEnabled: template?.archetype === "generative",
    adapter: template?.archetype === "external" ? "codex" : null,
    icon: template?.icon,
    autoRouteEnabled: true,
    autonomy: "adaptive",
    temperature: template?.archetype && template.archetype !== "native" ? undefined : 0.3,
    referenceTransferPolicy: "ask",
    ...preset,
  };
}

export function asStudioInput(form: StudioForm, existing: boolean, enabled = true): SaveAgentInput {
  const { imageEnabled: _imageEnabled, responseFormat, ...fields } = form;
  const archetype = inferStudioKind(form);
  const external = archetype === "external";
  const generative = archetype === "generative";
  return {
    ...fields,
    enabled,
    archetype,
    outputFormat: generative ? form.outputFormat : responseFormat,
    studio: true,
    createOnly: !existing,
    displayName: form.displayName?.trim(),
    stylePrompt: generative ? form.stylePrompt : null,
    outputType: generative ? form.outputType ?? "image_generation" : null,
    imageModel: generative ? form.imageModel : null,
    adapter: form.adapter ?? null,
    executablePath: external ? form.executablePath : null,
    executionRuntime: external ? form.executionRuntime ?? "local" : null,
    projectId: external ? form.projectId : null,
    workspacePath: null,
    workspaceAccess: external ? (form.workspaceAccess === "worktree" ? "worktree" : "read_only") : null,
    remoteServerId: external && form.executionRuntime === "remote" ? form.remoteServerId : null,
  };
}

export function applySuggestion(form: StudioForm, draft: AgentDraftSuggestion, name: string): StudioForm {
  const adapter = draft.kind === "external"
    ? adapterIds.find((id) => draft.suggested_tools.includes(id)) ?? "codex"
    : null;
  return {
    ...form,
    name,
    displayName: draft.name,
    adapter,
    imageEnabled: draft.kind === "generative",
    executablePath: null,
    executionRuntime: adapter ? "local" : null,
    remoteServerId: null,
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
    mcpServers: draft.attachable_mcp_servers,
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
  return [{ value: "", label: images ? "Default image model" : "Auto / Primary" },
    ...values.flatMap((value) => value ? [{ value, label: value }] : [])];
}

export const defaultVariants = { count: 4, fidelity: "balanced", preserve_palette: true, aspect_ratio: "1:1" } as const;
export type { AgentArchetype };
