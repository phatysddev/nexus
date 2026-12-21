import { useEffect, useRef, useState } from "react";
import type { ChatMessage, VariantArtifactOutput } from "../../../types";
import type { RoutingDecision } from "../../../types/chat";
import {
  generateAssetVariants,
  isTauriRuntime,
  listOllamaModels,
  pickSavePath,
  saveArtifactAs,
  sendChat,
  subscribe,
} from "../api";
import {
  type AttachedImage,
  type ChatViewProps,
  newId,
  type UiMessage,
} from "../chat";
import { useArtifacts } from "./useArtifacts";

export function useChat({
  agents,
  selectedAgent,
  onSelectAgent,
  models,
  routing,
  privacy,
  temporaryChat,
  onToggleTemporaryChat,
  enterToSend = true,
  expandSummaryByDefault = false,
  newChatNonce = 0,
  initialDraft,
  onConsumeInitialDraft,
  onAfterSend,
  onOpenApprovals,
  onOpenTasks,
  projects = [],
}: ChatViewProps) {
  const [conversationId, setConversationId] = useState<string>(() => newId());
  const [messages, setMessages] = useState<UiMessage[]>([]);
  const [threads, setThreads] = useState<{ id: string; messages: UiMessage[] }[]>([]);
  const [draft, setDraft] = useState("");
  const [selectedModel, setSelectedModel] = useState<string>("");
  const [ollamaModelIds, setOllamaModelIds] = useState<string[]>([]);
  const [attachedImages, setAttachedImages] = useState<AttachedImage[]>([]);
  const [sending, setSending] = useState(false);
  const [autoRoute, setAutoRoute] = useState(true);
  const [pendingRoute, setPendingRoute] = useState<RoutingDecision | null>(null);
  const [error, setError] = useState<string | null>(null);
  const { copiedId, previewImage, setPreviewImage, handleCopyPath, handleReveal } =
    useArtifacts(setError);
  const endRef = useRef<HTMLDivElement | null>(null);
  const attachmentGeneration = useRef(0);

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
    endRef.current?.scrollIntoView({
      behavior: document.documentElement.dataset.reduceMotion === "true" ? "auto" : "smooth",
    });
  }, [messages.length, sending, pendingRoute]);

  useEffect(() => {
    if (!inTauri) return;
    return subscribe("chat:agent_routed", (event) => {
      if (event.conversationId === conversationId) setPendingRoute(event.routingDecision);
    });
  }, [inTauri, conversationId]);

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

  async function handleAttachFiles(fileList: FileList | File[]) {
    const generation = attachmentGeneration.current;
    const files = Array.from(fileList);
    for (const file of files) {
      try {
        const dataUrl = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result ?? ""));
          reader.onerror = () => reject(new Error(`Failed to read ${file.name}`));
          reader.readAsDataURL(file);
        });
        if (generation === attachmentGeneration.current) {
          setAttachedImages((prev) => [
            ...prev,
            { id: newId(), filename: file.name, dataUrl },
          ]);
        }
      } catch (e) {
        if (generation === attachmentGeneration.current) setError(String(e));
      }
    }
  }

  function handleRemoveAttachment(id: string) {
    setAttachedImages((prev) => prev.filter((a) => a.id !== id));
  }

  function handleUseVariantAsReference(variant: VariantArtifactOutput) {
    const name = variant.filePath.split(/[/\\]/).pop() ?? `variant-${variant.variantIndex + 1}.png`;
    setAttachedImages((prev) => [
      ...prev,
      {
        id: newId(),
        filename: name,
        dataUrl: variant.imageDataUrl,
        filePath: variant.filePath,
      },
    ]);
  }

  async function handleExportArtifact(filePath: string) {
    if (!inTauri) return;
    const baseName = filePath.split(/[/\\]/).pop() ?? "artifact.png";
    const defaultName = baseName.replace(/(\.[^.]+)$/, "-export$1");
    try {
      const selected = await pickSavePath(defaultName);
      if (!selected) return;
      const saved = await saveArtifactAs(filePath, selected.path, selected.token);
      await handleReveal(saved);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleGenerateMoreVariants(
    sourcePrompt: string,
    parentArtifactId: string,
    refPath?: string,
  ) {
    if (!inTauri || sending) return;
    setError(null);
    setSending(true);
    try {
      const res = await generateAssetVariants({
        conversationId,
        agentName: activeAgent?.name,
        prompt: sourcePrompt,
        parentArtifactId,
        referencePaths: refPath ? [refPath] : [],
        localOnly: localOnlyActive,
        temporary: temporaryChat,
      });
      setMessages((prev) => [
        ...prev,
        {
          id: newId(),
          createdAt: Date.now(),
          role: "assistant",
          sourcePrompt,
          agent: res.agent,
          content:
            res.pendingApprovals.length > 0
              ? "Cloud image transfer paused at the Approval Gate."
              : `Generated ${res.variants.length} additional asset variant(s).`,
          model: res.model,
          imageModel: res.model,
          enhancedPrompt: res.promptUsed,
          variants: res.variants,
          costUsd: res.costUsd,
          fellBack: res.fellBack,
          statusMessage: res.statusMessage,
          pendingApprovals: res.pendingApprovals,
        },
      ]);
      await onAfterSend();
    } catch (e) {
      setError(String(e));
    } finally {
      setSending(false);
    }
  }

  async function submitPrompt(rawPrompt: string, options?: { general?: boolean; agent?: string; projectId?: string }) {
    const prompt = rawPrompt.trim();
    if (!prompt || sending) return;

    if (!inTauri) {
      setError("Tauri backend is not attached in standalone browser preview.");
      return;
    }

    const currentAttachments = options ? [] : attachedImages;
    const agentName = options?.general ? undefined : options?.agent ?? activeAgent?.name;
    setError(null);
    setDraft("");
    if (!options) setAttachedImages([]);

    const userMsg: UiMessage = {
      id: newId(),
      createdAt: Date.now(),
      role: "user",
      content: prompt,
      agent: agentName,
    };
    const priorHistory: ChatMessage[] = messages.map((m) => ({
      role: m.role,
      content: m.content,
    }));

    setMessages((prev) => [...prev, userMsg]);
    setPendingRoute(null);
    setSending(true);

    try {
      if (currentAttachments.length > 0) {
        const res = await generateAssetVariants({
          conversationId,
          agentName: activeAgent?.name,
          prompt,
          referencePaths: currentAttachments
            .filter((a) => Boolean(a.filePath))
            .map((a) => a.filePath!),
          referenceUploads: currentAttachments
            .filter((a) => !a.filePath)
            .map((a) => ({ filename: a.filename, dataBase64: a.dataUrl })),
          localOnly: localOnlyActive,
          temporary: temporaryChat,
        });
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            createdAt: Date.now(),
            role: "assistant",
            sourcePrompt: prompt,
            agent: res.agent,
            content:
              res.pendingApprovals.length > 0
                ? "Private reference image transfer paused at the Approval Gate."
                : `Generated ${res.variants.length} asset variant(s) (EXIF stripped: ${res.exifStripped ? "yes" : "no"}).`,
            model: res.model,
            imageModel: res.model,
            enhancedPrompt: res.promptUsed,
            variants: res.variants,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
            statusMessage: res.statusMessage,
            pendingApprovals: res.pendingApprovals,
          },
        ]);
      } else {
        const res = await sendChat({
          conversationId,
          messages: [...priorHistory, { role: "user", content: prompt }],
          model: !agentName ? selectedModel || undefined : undefined,
          temporary: temporaryChat,
          localOnly: localOnlyActive,
          autoRoute: !options?.general && autoRoute,
          agentName,
          projectId: options?.projectId,
        });
        const { agentRun, variantsRun, goalResult } = res;
        setMessages((prev) => [
          ...prev,
          {
            id: newId(),
            createdAt: Date.now(),
            role: "assistant",
            sourcePrompt: prompt,
            agent: res.routingDecision?.selectedAgentId ?? undefined,
            routingDecision: res.routingDecision ?? undefined,
            needsProject: res.needsProject,
            content: res.content,
            model: res.model || goalResult?.plan.modelUsed,
            tier: res.tier || (goalResult ? "planning" : undefined),
            imageModel: agentRun?.imageModel ?? variantsRun?.model,
            enhancedPrompt: agentRun?.enhancedPrompt ?? variantsRun?.promptUsed,
            imageDataUrl: agentRun?.imageDataUrl,
            artifactPath: agentRun?.artifactPath ?? goalResult?.artifactPath,
            variants: variantsRun?.variants,
            brainSources: res.brainSources,
            brainCitations: res.brainCitations,
            inputTokens: res.inputTokens,
            cachedTokens: res.cachedTokens,
            outputTokens: res.outputTokens,
            costUsd: res.costUsd,
            fellBack: res.fellBack,
            statusMessage: agentRun?.statusMessage ?? variantsRun?.statusMessage,
            toolCalls: agentRun?.toolCalls,
            citations: agentRun?.citations,
            pendingApprovals: agentRun?.pendingApprovals ?? variantsRun?.pendingApprovals ??
              (goalResult?.pendingApproval ? [goalResult.pendingApproval] : []),
            goalResult: goalResult ?? undefined,
          },
        ]);
      }
      await onAfterSend();
    } catch (e) {
      setError(String(e));
    } finally {
      setPendingRoute(null);
      setSending(false);
    }
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (enterToSend) {
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        void submitPrompt(draft);
      }
    } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void submitPrompt(draft);
    }
  }

  function handleNewChat() {
    if (sending) return;
    attachmentGeneration.current += 1;
    saveCurrentThread();
    setMessages([]);
    setConversationId(newId());
    setError(null);
    setDraft("");
    setAttachedImages([]);
  }

  function saveCurrentThread() {
    if (temporaryChat || messages.length === 0) return;
    setThreads((previous) => [
      { id: conversationId, messages },
      ...previous.filter((thread) => thread.id !== conversationId),
    ]);
  }

  function handleSwitchThread(id: string) {
    if (sending || id === conversationId) return;
    const thread = threads.find((item) => item.id === id);
    if (!thread) return;
    attachmentGeneration.current += 1;
    saveCurrentThread();
    setConversationId(thread.id);
    setMessages(thread.messages);
    setDraft("");
    setAttachedImages([]);
    setError(null);
    if (temporaryChat) onToggleTemporaryChat(false);
  }

  function handleToggleTemporary(next: boolean) {
    if (sending || next === temporaryChat) return;
    handleNewChat();
    onToggleTemporaryChat(next);
  }

  const lastNonceRef = useRef(newChatNonce);
  useEffect(() => {
    if (newChatNonce !== lastNonceRef.current) {
      lastNonceRef.current = newChatNonce;
      handleNewChat();
    }
  }, [newChatNonce]);

  return {
    selectedAgent, onSelectAgent, models, routing, localOnlyActive, temporaryChat,
    expandSummaryByDefault, enterToSend,
    onOpenApprovals, onOpenTasks, messages, setDraft, draft,
    attachedImages, handleAttachFiles, handleRemoveAttachment,
    handleUseVariantAsReference, handleGenerateMoreVariants, handleExportArtifact,
    selectedModel, setSelectedModel, sending, setError,
    error, copiedId, setPreviewImage, previewImage,
    endRef, activeAgent, enabledAgents, headerImageModel,
    modelChoices, submitPrompt, handleKeyDown,
    autoRoute, setAutoRoute, pendingRoute, projects,
    threads, conversationId, handleSwitchThread, handleToggleTemporary,
    handleNewChat, handleReveal, handleCopyPath,
  };
}

export type ChatModel = ReturnType<typeof useChat>;
