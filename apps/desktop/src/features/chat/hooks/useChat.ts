import { useEffect, useRef, useState } from "react";
import type { VariantArtifactOutput } from "../../../types";
import {
  isTauriRuntime,
  listOllamaModels,
} from "../api";
import {
  type AttachedImage,
  type ChatViewProps,
  newId,
  type UiMessage,
} from "../chat";
import { useArtifacts } from "./useArtifacts";
import { useChatRequests } from "./useChatRequests";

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
  const [autoRoute, setAutoRoute] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const { copiedId, previewImage, setPreviewImage, handleCopyPath, handleReveal, handleExportArtifact } =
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

  const {
    sending, activity, clearActivity, submitPrompt, handleGenerateMoreVariants,
  } = useChatRequests({
    conversationId, messages, setMessages, setDraft, attachedImages, setAttachedImages,
    selectedAgent: activeAgent?.name, selectedModel, autoRoute, temporaryChat,
    localOnlyActive, setError, onAfterSend,
  });

  useEffect(() => {
    endRef.current?.scrollIntoView({
      behavior: document.documentElement.dataset.reduceMotion === "true" ? "auto" : "smooth",
    });
  }, [messages.length, activity]);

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
    clearActivity();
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
    clearActivity();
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
    autoRoute, setAutoRoute, activity, clearActivity, projects,
    agents,
    threads, conversationId, handleSwitchThread, handleToggleTemporary,
    handleNewChat, handleReveal, handleCopyPath,
  };
}

export type ChatModel = ReturnType<typeof useChat>;
