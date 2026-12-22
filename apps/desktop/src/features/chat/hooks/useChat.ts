import { catalogModels } from "../../../lib/modelCatalog";
import { useEffect, useRef, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import {
  getBuiltinToolsSettings,
  isTauriRuntime,
  updateBuiltinToolsSettings,
} from "../api";
import { type ChatViewProps, newId } from "../chat";
import { useChatSession } from "../context/ChatSessionContext";
import { useArtifacts } from "./useArtifacts";

export function useChat({
  agents,
  models,
  providers,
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

  const [builtinToolsEnabled, setBuiltinToolsEnabled] = useState(true);
  const [codingToolsEnabled, setCodingToolsEnabled] = useState(false);
  const [builtinToolsSaving, setBuiltinToolsSaving] = useState(false);
  const toast = useToast();
  const { copiedId, handleCopyPath, handleReveal, handleExportArtifact } =
    useArtifacts(setError);
  const messageScrollRef = useRef<HTMLDivElement | null>(null);

  const inTauri = isTauriRuntime();
  useEffect(() => {
    if (!inTauri) return;
    void getBuiltinToolsSettings()
      .then((res) => {
        setBuiltinToolsEnabled(res.enableBuiltinTools);
        setCodingToolsEnabled(res.enableCodingTools);
      })
      .catch(() => {});
  }, [inTauri]);

  async function handleToggleBuiltinTools(next: boolean) {
    setBuiltinToolsEnabled(next);
    if (!inTauri) return;
    setBuiltinToolsSaving(true);
    try {
      const updated = await updateBuiltinToolsSettings({ enableBuiltinTools: next });
      setBuiltinToolsEnabled(updated.enableBuiltinTools);
      setCodingToolsEnabled(updated.enableCodingTools);
    } catch (err) {
      setBuiltinToolsEnabled(!next);
      setError(String(err));
    } finally {
      setBuiltinToolsSaving(false);
    }
  }
  async function handleToggleCodingTools(next: boolean) {
    if (!builtinToolsEnabled || temporaryChat || builtinToolsSaving) return;
    setCodingToolsEnabled(next);
    if (!inTauri) return;
    setBuiltinToolsSaving(true);
    try {
      const updated = await updateBuiltinToolsSettings({ enableCodingTools: next });
      setBuiltinToolsEnabled(updated.enableBuiltinTools);
      setCodingToolsEnabled(updated.enableCodingTools);
    } catch (err) {
      setCodingToolsEnabled(!next);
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

  const modelChoices = catalogModels(providers, localOnlyActive ? "ollama" : undefined)
    .filter((entry) => entry.capabilities.includes("text"))
    .map((entry) => entry.value);
  const catalogSelection = modelChoices.includes(selectedModel) ? selectedModel : "";

  useEffect(() => {
    if (selectedModel && !catalogSelection) setSelectedModel("");
  }, [catalogSelection, selectedModel, setSelectedModel]);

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
    artifactId?: string;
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
              artifactId: image.artifactId,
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
    selectedModel: catalogSelection, setSelectedModel, sending, setError,
    error, copiedId, messageScrollRef, activeAgent, enabledAgents, headerImageModel,
    modelChoices, submitPrompt, handleKeyDown, autoRoute, setAutoRoute,
    activity, clearActivity, projects, agents,
    threads, threadsLoading, refreshThreads, conversationId, activeThreadTitle,
    sessionIdleResetHours, expiredPreviousThread,
    handleSwitchThread, handleDeleteThread, handleToggleTemporary,
    handleNewChat, handleReveal, handleCopyPath,
    builtinToolsEnabled, builtinToolsSaving, handleToggleBuiltinTools,
    codingToolsEnabled, handleToggleCodingTools,
  };
}

export type ChatModel = ReturnType<typeof useChat>;
