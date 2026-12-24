import { useCallback, useEffect, useRef, useState } from "react";
import type { AgentDraftSuggestion, AgentSummary, ExternalAdapterKind } from "../../../types/agent";
import type { McpServerSummary, RemoteRuntimeSummary } from "../../../types";
import { redactSecrets } from "../../../lib/redact";
import type { AgentsViewProps } from "../agents";
import { draftAgentFromPrompt, isTauriRuntime, listMcpServers, listRemoteRuntimes, saveAgent } from "../api";
import { applySuggestion, asStudioInput, availableSlug, inferStudioKind, initialStudioForm, normalizeAgentSlug, withTemplateConnectors, type StudioForm } from "../studio";
import type { AgentTemplate } from "../templates";

export interface AgentStudioProps extends AgentsViewProps {
  agent?: AgentSummary;
  template?: AgentTemplate;
  onClose: () => void;
}

export function useAgentStudio(props: AgentStudioProps) {
  const { agent, agents, template, localOnlyActive, onRefreshAgents, onRefreshTelemetry, onClose } = props;
  const [initial] = useState(() => ({
    ...initialStudioForm(agent, template),
    ...(template && { name: availableSlug(template.id, agents) }),
  }));
  const [form, setForm] = useState(initial);
  const [prompt, setPrompt] = useState("");
  const [promptOpen, setPromptOpen] = useState(false);
  const [brainOpen, setBrainOpen] = useState(() => initial.brainEnabled ?? Boolean(initial.brain?.length ||
    template?.preset.suggestedTools?.includes("Personal Brain")));
  const [engineNote, setEngineNote] = useState("");
  const [draft, setDraft] = useState<AgentDraftSuggestion>();
  const [snapshot, setSnapshot] = useState<{ form: StudioForm; brainOpen: boolean; engineNote: string }>();
  const [draftError, setDraftError] = useState("");
  const [busy, setBusy] = useState<"draft" | "save" | "reference" | null>(null);
  const [error, setError] = useState("");
  const [servers, setServers] = useState<McpServerSummary[]>([]);
  const [remotes, setRemotes] = useState<RemoteRuntimeSummary[]>([]);
  const inTauri = isTauriRuntime();
  const slugValid = agent ? /^[a-z0-9-]+$/.test(form.name) : /^[a-z0-9-]{1,64}$/.test(form.name);
  const collision = !agent && agents.some((entry) => entry.name === form.name);
  const valid = slugValid && !collision && Boolean(form.displayName?.trim()) &&
    (form.schedule == null || Boolean(form.schedule.trim()));
  const kind = inferStudioKind(form);
  const registered = !form.projectId || props.projects.some((project) => project.id === form.projectId);
  const input = useCallback((enabled = true) => asStudioInput(
    { ...form, brainEnabled: brainOpen, projectId: registered ? form.projectId : null }, Boolean(agent), enabled,
  ), [agent, form, registered, brainOpen]);
  const pendingTemplate = useRef(template);

  useEffect(() => {
    if (!inTauri) return;
    let active = true;
    void listMcpServers().then((result) => {
      if (!active) return;
      setServers(result);
      const next = pendingTemplate.current;
      pendingTemplate.current = undefined;
      if (next) setForm((prev) => prev.mcpServers ? prev : withTemplateConnectors(prev, next, result));
    })
      .catch((reason) => { if (active) setError(redactSecrets(String(reason))); });
    void listRemoteRuntimes().then((result) => { if (active) setRemotes(result); })
      .catch((reason) => { if (active) setError(redactSecrets(String(reason))); });
    return () => { active = false; };
  }, [inTauri]);

  function patch(fields: Partial<StudioForm>) {
    setForm((prev) => ({ ...prev, ...fields }));
  }

  function setDisplayName(displayName: string) {
    const automaticSlug = (name: string) => name.trim() ? normalizeAgentSlug(name) || "new-agent" : "";
    setForm((prev) => {
      const keepId = agent || prev.referenceImages?.length ||
        prev.name && prev.name !== automaticSlug(prev.displayName ?? "");
      return { ...prev, displayName, name: keepId ? prev.name : automaticSlug(displayName) };
    });
  }

  function loadTemplate(next: AgentTemplate) {
    pendingTemplate.current = servers.length ? undefined : next;
    const base = initialStudioForm(undefined, next);
    const preset = servers.length ? withTemplateConnectors(base, next, servers) : base;
    setForm(agent ? { ...preset, name: agent.name } : { ...preset, name: availableSlug(next.id, agents) });
    setDraft(undefined);
    setSnapshot(undefined);
    setBrainOpen(Boolean(next.preset.suggestedTools?.includes("Personal Brain")));
    setEngineNote("");
    setPrompt("");
    setPromptOpen(false);
    setDraftError("");
    setError("");
  }

  function selectAdapter(adapter: ExternalAdapterKind) {
    const selected = form.adapter === adapter ? null : adapter;
    setEngineNote(selected && kind === "generative" ? "Image & Asset Generation turned off for external execution." : "");
    patch({ adapter: selected, imageEnabled: false, executablePath: null, workspacePath: null });
  }

  function toggleImages(enabled: boolean) {
    setEngineNote(enabled && kind === "external" ? "External agent turned off for image generation." : "");
    patch({ imageEnabled: enabled, adapter: null, workspacePath: null });
  }

  function toggleBrain(enabled: boolean) {
    setBrainOpen(enabled);
    if (!enabled) patch({ brain: [] });
  }

  async function generate() {
    if (!prompt.trim() || busy || !inTauri) return;
    pendingTemplate.current = undefined;
    setBusy("draft");
    setDraftError("");
    try {
      const result = await draftAgentFromPrompt({
        description: prompt.trim(),
        local_only: localOnlyActive,
      });
      const before = form;
      const id = agent?.name ?? (before.referenceImages?.length ? before.name : availableSlug(result.id_slug, agents));
      setSnapshot({ form: before, brainOpen, engineNote });
      setForm(applySuggestion(before, result, id));
      setBrainOpen(result.suggested_tools.includes("personal_brain"));
      setEngineNote(kind === "external" && result.kind === "generative"
        ? "External agent turned off for image generation."
        : kind === "generative" && result.kind === "external" ? "Image & Asset Generation turned off for external execution." : "");
      setPromptOpen(false);
      setDraft(result);
      void onRefreshTelemetry?.().catch(() => {});
    } catch (reason) {
      const message = redactSecrets(String(reason));
      setDraftError(/local-only mode active/i.test(message) ? "Local-only mode active — configure manually below or start Ollama." : message);
    } finally {
      setBusy(null);
    }
  }

  function undo() {
    if (snapshot) {
      setForm(snapshot.form);
      setBrainOpen(snapshot.brainOpen);
      setEngineNote(snapshot.engineNote);
    }
    setSnapshot(undefined);
    setDraft(undefined);
  }

  async function save(enabled: boolean) {
    if (busy || !inTauri || !valid) return;
    setError("");
    setBusy("save");
    try {
      await saveAgent(input(enabled));
      await onRefreshAgents().catch(() => {});
      onClose();
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setBusy(null);
    }
  }

  return {
    ...props, form, kind, patch, setDisplayName, valid, collision, draft, draftError, busy,
    setBusy, error, setError, inTauri, input, prompt, setPrompt, promptOpen, setPromptOpen,
    generate, undo, loadTemplate, selectAdapter, toggleImages, engineNote, brainOpen, toggleBrain,
    save, servers, remotes,
  };
}

export type StudioModel = ReturnType<typeof useAgentStudio>;
