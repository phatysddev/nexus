import { useEffect, useRef, useState } from "react";
import { type ChatMessage } from "../../../types";
import {
  isTauriRuntime,
  listOllamaModels,
  planAndDispatchGoal,
  runAgent,
  runGenerativeAgent,
  sendChat,
} from "../api";
import { type ChatViewProps, newId, type UiMessage } from "../chat";
import { useArtifacts } from "./useArtifacts";

export function useChat({
  agents,
  selectedAgent,
  onSelectAgent,
  models,
  routing,
  privacy,
  temporaryChat,
  initialDraft,
  onConsumeInitialDraft,
  onAfterSend,
  onOpenApprovals,
  onOpenTasks,
  projects = [],
}: ChatViewProps) {
  const [conversationId, setConversationId] = useState<string>(() => newId());
  const [messages, setMessages] = useState<UiMessage[]>([]);
  const [draft, setDraft] = useState("");
  const [selectedModel, setSelectedModel] = useState<string>("");
  const [ollamaModelIds, setOllamaModelIds] = useState<string[]>([]);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { copiedId, previewImage, setPreviewImage, handleCopyPath, handleReveal } =
    useArtifacts(setError);
  const endRef = useRef<HTMLDivElement | null>(null);

  const inTauri = isTauriRuntime();
  const localOnlyActive = Boolean(
    privacy?.localOnlyRequests || privacy?.cloudModelUsage === false,
  );
  const activeAgent = agents.find((a) => a.name === selectedAgent) ?? null;
  const enabledAgents = agents.filter((a) => a.enabled);

  // Match the header pill to the exact resolved image model used by router.rs
  // (preferring the latest executed imageModel for the active agent if a fallback occurred).
  const latestActiveRunImageModel = activeAgent
    ? [...messages]
        .reverse()
        .find(
          (m) =>
            m.role === "assistant" &&
            m.agent === activeAgent.name &&
            Boolean(m.imageModel),
        )?.imageModel
    : null;
  const headerImageModel =
    latestActiveRunImageModel ?? activeAgent?.imageModel ?? null;

  useEffect(() => {
    endRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [messages.length, sending]);

  useEffect(() => {
    if (initialDraft) {
      setDraft(initialDraft);
      onConsumeInitialDraft?.();
    }
  }, [initialDraft, onConsumeInitialDraft]);

  useEffect(() => {
    if (!inTauri) return;
    void listOllamaModels()
      .then((res) => setOllamaModelIds(res.models.map((m) => m.modelId)))
      .catch(() => {});
  }, [inTauri]);

  useEffect(() => {
    if (localOnlyActive && selectedModel && !selectedModel.startsWith("ollama/")) {
      setSelectedModel("");
    }
  }, [localOnlyActive, selectedModel]);

  const localChoices = Array.from(
    new Set(
      [routing?.localInference, ...ollamaModelIds, "ollama/llama3.2"].filter(
        (m): m is string => Boolean(m && m.startsWith("ollama/")),
      ),
    ),
  );

  const modelChoices = localOnlyActive
    ? localChoices
    : Array.from(
        new Set(
          [
            models?.primary,
            models?.triage,
            models?.planning,
            models?.multimodal,
            models?.fallback,
            "anthropic/claude-sonnet-4-20250514",
            "anthropic/claude-3-5-haiku-latest",
            ...localChoices,
          ].filter((m): m is string => Boolean(m)),
        ),
      );

  const starterPrompt =
    activeAgent?.name === "pixel-gen-style"
      ? "Create a Pixel Art mage character for my game"
      : activeAgent?.name === "my-subscription"
        ? "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?"
        : "Summarize what you know about me from my Personal Brain.";

  async function submitPrompt(rawPrompt: string) {
    const prompt = rawPrompt.trim();
    if (!prompt || sending) return;

    if (!inTauri) {
      setError("Tauri backend is not attached in standalone browser preview.");
      return;
    }

    setError(null);
    setDraft("");

    const userMsg: UiMessage = {
      id: newId(),
      role: "user",
      content: prompt,
      agent: activeAgent?.name,
    };
    const priorHistory: ChatMessage[] = messages.map((m) => ({
      role: m.role,
      content: m.content,
    }));

    setMessages((prev) => [...prev, userMsg]);
    setSending(true);

    const lowerPrompt = prompt.toLowerCase();
    const matchedProject = projects.find(
      (p) =>
        lowerPrompt.includes(p.name.toLowerCase()) ||
        lowerPrompt.includes(p.id.toLowerCase()),
    );
    const isSecurityGoal = lowerPrompt.startsWith("/fix ") ||
      activeAgent?.archetype === "external" ||
      ((lowerPrompt.includes("security audit") || lowerPrompt.includes("audit")) &&
        (Boolean(matchedProject) ||
          lowerPrompt.includes("google sheets") ||
          lowerPrompt.includes("proovexa")));

    try {
      if (isSecurityGoal) {
        const res = await planAndDispatchGoal({
          goalPrompt: prompt,
          projectId: activeAgent?.projectId ?? matchedProject?.id ?? null,
          priority: "high",
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            sourcePrompt: prompt,
            agent: res.task.assignedAgentId ?? "nexus-orchestrator",
            content: res.markdownSummary,
            model: res.plan.modelUsed,
            tier: "planning",
            brainSources: res.plan.brainSources,
            artifactPath: res.artifactPath,
            statusMessage:
              res.pendingApproval
                ? res.pendingApproval.serverId === "worktree" ? "Code changes awaiting approval" : "Google Sheets export awaiting approval"
                : `${res.findings.length} findings synthesized`,
            pendingApprovals: res.pendingApproval ? [res.pendingApproval] : [],
            goalResult: res,
          },
        ]);
      } else if (
        activeAgent &&
        (activeAgent.archetype === "generative" || Boolean(activeAgent.imageModel))
      ) {
        const res = await runGenerativeAgent({
          conversationId,
          agentName: activeAgent.name,
          prompt,
          history: priorHistory,
          temporary: temporaryChat,
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            sourcePrompt: prompt,
            agent: res.agent,
            content: res.content,
            model: res.model,
            tier: res.tier,
            imageModel: res.imageModel,
            enhancedPrompt: res.enhancedPrompt,
            imageDataUrl: res.imageDataUrl,
            artifactPath: res.artifactPath,
            brainSources: res.brainSources,
            brainCitations: res.brainCitations,
            inputTokens: res.inputTokens,
            cachedTokens: res.cachedTokens,
            outputTokens: res.outputTokens,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
          },
        ]);
      } else if (activeAgent) {
        const res = await runAgent({
          conversationId,
          agentName: activeAgent.name,
          prompt,
          history: priorHistory,
          temporary: temporaryChat,
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            sourcePrompt: prompt,
            agent: res.agent,
            content: res.content,
            model: res.model,
            tier: res.tier,
            brainSources: res.brainSources,
            brainCitations: res.brainCitations,
            inputTokens: res.inputTokens,
            cachedTokens: res.cachedTokens,
            outputTokens: res.outputTokens,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
            statusMessage: res.statusMessage,
            toolCalls: res.toolCalls,
            citations: res.citations,
            pendingApprovals: res.pendingApprovals,
          },
        ]);
      } else {
        const res = await sendChat({
          conversationId,
          messages: [...priorHistory, { role: "user", content: prompt }],
          model: selectedModel || undefined,
          temporary: temporaryChat,
          localOnly: localOnlyActive,
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            role: "assistant",
            sourcePrompt: prompt,
            content: res.content,
            model: res.model,
            tier: res.tier,
            brainSources: res.brainSources,
            brainCitations: res.brainCitations,
            inputTokens: res.inputTokens,
            cachedTokens: res.cachedTokens,
            outputTokens: res.outputTokens,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
          },
        ]);
      }
      await onAfterSend();
    } catch (e) {
      setError(String(e));
    } finally {
      setSending(false);
    }
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      void submitPrompt(draft);
    }
  }

  function handleNewChat() {
    setMessages([]);
    setConversationId(newId());
    setError(null);
  }

  return {
    selectedAgent, onSelectAgent, models, routing, localOnlyActive, temporaryChat,
    onOpenApprovals, onOpenTasks, messages, setDraft, draft,
    selectedModel, setSelectedModel, sending, setError,
    error, copiedId, setPreviewImage, previewImage,
    endRef, activeAgent, enabledAgents, headerImageModel,
    modelChoices, starterPrompt, submitPrompt, handleKeyDown,
    handleNewChat, handleReveal, handleCopyPath,
  };
}

export type ChatModel = ReturnType<typeof useChat>;
