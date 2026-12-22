import { useEffect, useRef, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import {
  getBuiltinToolsSettings,
  isTauriRuntime,
  listOllamaModels,
  updateBuiltinToolsSettings,
} from "../api";
import { type ChatViewProps, newId } from "../chat";
import { useChatSession } from "../context/ChatSessionContext";
import { useArtifacts } from "./useArtifacts";

export function useChat({
  agents,
  models,
  routing,
  privacy,
  enterToSend = true,
  expandSummaryByDefault = false,
  showSourceReferences = true,
  onOpenKnowledge,
  onOpenApprovals,
  onOpenTasks,
  projects = [],
}: ChatViewProps) {
  const session = useChatSession();
  const {
    activeThreadId: conversationId,
    activeArtifactId, selectActiveArtifact, applyApproval,
    activeThreadTitle,
    sessionIdleResetHours,
    messages,
    draftInput: draft,
    setDraftInput: setDraft,
    pendingAttachments: attachedImages,
    setPendingAttachments: setAttachedImages,
    attachmentGeneration,
    isStreaming: sending,
    activity,
    clearActivity,
    error,
    setError,
    selectedAgent,
    setSelectedAgent: onSelectAgent,
    selectedModel,
    setSelectedModel,
    autoRoute,
    setAutoRoute,
    temporaryMode: temporaryChat,
    toggleTemporaryMode: handleToggleTemporary,
    expiredPreviousThread,
    threads,
    threadsLoading,
    refreshThreads,
    startNewConversation: handleNewChat,
    selectThread: handleSwitchThread,
    deleteThread: handleDeleteThread,
    submitPrompt,
    handleGenerateMoreVariants,
  } = session;

  const [ollamaModelIds, setOllamaModelIds] = useState<string[]>([]);
  const [builtinToolsEnabled, setBuiltinToolsEnabled] = useState(true);
  const [builtinToolsSaving, setBuiltinToolsSaving] = useState(false);
  const toast = useToast();
  const { copiedId, handleCopyPath, handleReveal, handleExportArtifact } =
    useArtifacts(setError);
  const messageScrollRef = useRef<HTMLDivElement | null>(null);

  const inTauri = isTauriRuntime();
  useEffect(() => {
    if (!inTauri) return;
    void getBuiltinToolsSettings()
      .then((res) => setBuiltinToolsEnabled(res.enableBuiltinTools))
      .catch(() => {});
  }, [inTauri]);

  async function handleToggleBuiltinTools(next: boolean) {
    setBuiltinToolsEnabled(next);
    if (!inTauri) return;
    setBuiltinToolsSaving(true);
    try {
      const updated = await updateBuiltinToolsSettings({ enableBuiltinTools: next });
      setBuiltinToolsEnabled(updated.enableBuiltinTools);
    } catch (err) {
      setBuiltinToolsEnabled(!next);
      setError(String(err));
    } finally {
      setBuiltinToolsSaving(false);
    }
  }
  const localOnlyActive = Boolean(
    privacy?.localOnlyRequests || privacy?.cloudModelUsage === false,
  );
  const activeAgent = agents.find((a) => a.name === selectedAgent) ?? null;
  const enabledAgents = agents.filter((a) => a.enabled);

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
    const messageScroll = messageScrollRef.current;
    messageScroll?.scrollTo({
      top: messageScroll.scrollHeight,
      behavior: document.documentElement.dataset.reduceMotion === "true" ? "auto" : "smooth",
    });
  }, [messages.length, activity]);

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
  }, [localOnlyActive, selectedModel, setSelectedModel]);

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

  function handleUseImageAsReference(image: {
    imageDataUrl: string;
    filePath?: string | null;
    filename?: string | null;
  }) {
    const key = image.filePath || image.imageDataUrl;
    const filename =
      image.filename ?? image.filePath?.split(/[/\\]/).pop() ?? "reference.png";
    setAttachedImages((prev) =>
      prev.some((item) => (item.filePath || item.dataUrl) === key)
        ? prev
        : [
            ...prev,
            {
              id: newId(),
              filename,
              dataUrl: image.imageDataUrl,
              filePath: image.filePath || undefined,
              variantReference: true,
            },
          ],
    );
    toast.success("Attached as reference image");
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

  return {
    selectedAgent, onSelectAgent, models, routing, localOnlyActive, temporaryChat,
    expandSummaryByDefault, showSourceReferences, onOpenKnowledge, enterToSend,
    onOpenApprovals, onOpenTasks, messages, setDraft, draft,
    attachedImages, handleAttachFiles, handleRemoveAttachment,
    handleUseImageAsReference, applyApproval, activeArtifactId, selectActiveArtifact, handleGenerateMoreVariants, handleExportArtifact,
    selectedModel, setSelectedModel, sending, setError,
    error, copiedId, messageScrollRef, activeAgent, enabledAgents, headerImageModel,
    modelChoices, submitPrompt, handleKeyDown, autoRoute, setAutoRoute,
    activity, clearActivity, projects, agents,
    threads, threadsLoading, refreshThreads, conversationId, activeThreadTitle,
    sessionIdleResetHours, expiredPreviousThread,
    handleSwitchThread, handleDeleteThread, handleToggleTemporary,
    handleNewChat, handleReveal, handleCopyPath,
    builtinToolsEnabled, builtinToolsSaving, handleToggleBuiltinTools,
  };
}

export type ChatModel = ReturnType<typeof useChat>;
