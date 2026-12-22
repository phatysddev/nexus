import { useCallback, useEffect, useRef, useState } from "react";
import type { AgentDraftSuggestion, AgentSummary, SaveAgentInput } from "../../../types/agent";
import type { McpServerSummary, RemoteRuntimeSummary } from "../../../types";
import { redactSecrets } from "../../../lib/redact";
import type { AgentsViewProps } from "../agents";
import { draftAgentFromPrompt, isTauriRuntime, listMcpServers, listRemoteRuntimes, saveAgent } from "../api";
import { applySuggestion, asStudioInput, availableSlug, initialStudioForm, normalizeAgentSlug } from "../studio";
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
  const [promptOpen, setPromptOpen] = useState(!agent && !template);
  const [fromTemplate, setFromTemplate] = useState(Boolean(template));
  const [preferredKind, setPreferredKind] = useState(false);
  const [draft, setDraft] = useState<AgentDraftSuggestion>();
  const [snapshot, setSnapshot] = useState<SaveAgentInput>();
  const [draftError, setDraftError] = useState("");
  const [busy, setBusy] = useState<"draft" | "save" | "reference" | null>(null);
  const [error, setError] = useState("");
  const [servers, setServers] = useState<McpServerSummary[]>([]);
  const [remotes, setRemotes] = useState<RemoteRuntimeSummary[]>([]);
  const inTauri = isTauriRuntime();
  const dirty = JSON.stringify(form) !== JSON.stringify(initial);
  const slugValid = /^[a-z0-9-]{1,64}$/.test(form.name);
  const collision = !agent && agents.some((entry) => entry.name === form.name);
  const valid = slugValid && !collision && Boolean(form.displayName?.trim());
  const kind = form.archetype ?? "native";
  const input = useCallback((enabled = agent?.enabled ?? true) => asStudioInput(form, Boolean(agent), enabled), [agent, form]);
  const formRef = useRef(form);
  useEffect(() => { formRef.current = form; }, [form]);

  useEffect(() => {
    if (!inTauri) return;
    let active = true;
    void listMcpServers().then((result) => { if (active) setServers(result); })
      .catch((reason) => { if (active) setError(redactSecrets(String(reason))); });
    void listRemoteRuntimes().then((result) => { if (active) setRemotes(result); })
      .catch((reason) => { if (active) setError(redactSecrets(String(reason))); });
    return () => { active = false; };
  }, [inTauri]);

  function patch(fields: Partial<SaveAgentInput>) {
    setForm((prev) => ({ ...prev, ...fields }));
  }

  function setDisplayName(displayName: string) {
    setForm((prev) => ({
      ...prev, displayName,
      name: agent || (prev.name && prev.name !== normalizeAgentSlug(prev.displayName ?? ""))
        ? prev.name : normalizeAgentSlug(displayName),
    }));
  }

  function loadTemplate(next: AgentTemplate) {
    const preset = initialStudioForm(undefined, next);
    setForm(agent ? { ...preset, name: agent.name } : { ...preset, name: availableSlug(next.id, agents) });
    setDraft(undefined);
    setSnapshot(undefined);
    setPreferredKind(true);
    setFromTemplate(true);
    setPrompt("");
    setPromptOpen(false);
    setDraftError("");
    setError("");
  }

  function reset() {
    setForm(initial);
    setPrompt("");
    setFromTemplate(Boolean(template));
    setPromptOpen(!agent && !template);
    setDraft(undefined);
    setSnapshot(undefined);
    setError("");
    setDraftError("");
    setPreferredKind(false);
  }

  async function generate() {
    if (!prompt.trim() || busy || !inTauri) return;
    setBusy("draft");
    setDraftError("");
    try {
      const result = await draftAgentFromPrompt({
        description: prompt.trim(),
        preferred_kind: preferredKind || agent || template ? kind : undefined,
        local_only: localOnlyActive,
      });
      const before = formRef.current;
      const id = agent?.name ?? (before.referenceImages?.length ? before.name : availableSlug(result.id_slug, agents));
      setSnapshot(before);
      setForm(applySuggestion(before, result, id));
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
    if (snapshot) setForm(snapshot);
    setSnapshot(undefined);
    setDraft(undefined);
  }

  async function save(enabled: boolean) {
    if (busy || !inTauri || !valid) return;
    setError("");
    setBusy("save");
    try {
      await saveAgent(input(enabled));
      await onRefreshAgents();
      onClose();
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setBusy(null);
    }
  }

  return {
    ...props, form, kind, patch, setDisplayName, dirty, valid, collision, draft, draftError, busy,
    setBusy, error, setError, inTauri, input, prompt, setPrompt, promptOpen, setPromptOpen, fromTemplate,
    generate, undo, reset, loadTemplate,
    setKind: (archetype: typeof kind) => { setPreferredKind(true); patch({ archetype }); },
    save, servers, remotes,
  };
}

export type StudioModel = ReturnType<typeof useAgentStudio>;
