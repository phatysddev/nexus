import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type Dispatch,
  type ReactNode,
  type SetStateAction,
} from "react";
import type { RouteId } from "../../../app/routes";
import type { ChatThreadSummary, PrivacyConfig } from "../../../types";
import {
  deleteChatThread,
  getChatThread,
  isTauriRuntime,
  listChatThreads,
  resolveActiveChatSession,
} from "../api";
import { newId, type AttachedImage, type ChatRunActivity, type UiMessage } from "../chat";
import { persistedMessageToUiMessage } from "../chatPersistence";
import { useChatIdleRollover } from "../hooks/useChatIdleRollover";
import { useChatApprovals } from "../hooks/useChatApprovals";
import { useChatRequests } from "../hooks/useChatRequests";

const DEFAULT_IDLE_RESET_HOURS = 24;

export interface ChatSessionContextValue {
  activeThreadId: string;
  activeThreadTitle: string | null;
  sessionIdleResetHours: number;
  messages: UiMessage[];
  activeArtifactId?: string;
  applyApproval: ReturnType<typeof useChatApprovals>;
  selectActiveArtifact: (messageId: string, artifactId: string) => void;
  draftInput: string;
  setDraftInput: Dispatch<SetStateAction<string>>;
  pendingAttachments: AttachedImage[];
  setPendingAttachments: Dispatch<SetStateAction<AttachedImage[]>>;
  attachmentGeneration: React.MutableRefObject<number>;
  registerBlobUrl: (url?: string | null) => void;
  revokeBlobUrl: (url?: string | null) => void;
  isStreaming: boolean;
  stop: () => void;
  activity: ChatRunActivity | null;
  clearActivity: () => void;
  error: string | null;
  setError: Dispatch<SetStateAction<string | null>>;
  selectedAgent: string | null;
  setSelectedAgent: Dispatch<SetStateAction<string | null>>;
  selectedModel: string;
  setSelectedModel: Dispatch<SetStateAction<string>>;
  autoRoute: boolean;
  setAutoRoute: Dispatch<SetStateAction<boolean>>;
  temporaryMode: boolean;
  toggleTemporaryMode: (next: boolean) => void;
  expiredPreviousThread: ChatThreadSummary | null;
  threads: ChatThreadSummary[];
  threadsLoading: boolean;
  refreshThreads: (query?: string) => Promise<ChatThreadSummary[]>;
  startNewConversation: () => void;
  selectThread: (threadId: string) => Promise<void>;
  deleteThread: (threadId: string) => Promise<void>;
  submitPrompt: (
    rawPrompt: string,
    options?: { general?: boolean; agent?: string; projectId?: string; sourceArtifactId?: string },
  ) => Promise<void>;
  handleGenerateMoreVariants: (
    sourcePrompt: string,
    parentArtifactId: string,
    refPath?: string,
  ) => Promise<void>;
}

const ChatSessionContext = createContext<ChatSessionContextValue | null>(null);

export function ChatSessionProvider({
  activeRoute,
  projectId = null,
  defaultAutoRoute = true,
  preferencesReady,
  defaultTemporaryChat,
  privacy,
  onAfterSend,
  onApprovalSync,
  children,
}: {
  activeRoute: RouteId;
  projectId?: string | null;
  defaultAutoRoute?: boolean;
  preferencesReady: boolean;
  defaultTemporaryChat: boolean;
  privacy: PrivacyConfig | null;
  onAfterSend: () => Promise<void>;
  onApprovalSync: () => Promise<void>;
  children: ReactNode;
}) {
  const inTauri = isTauriRuntime();
  const scopedProjectId = projectId ?? undefined;
  const localOnlyActive = Boolean(
    privacy?.localOnlyRequests || privacy?.cloudModelUsage === false,
  );
  const [activeThreadId, setActiveThreadId] = useState<string>(() => newId());
  const [activeThreadTitle, setActiveThreadTitle] = useState<string | null>(null);
  const [idleReferenceMs, setIdleReferenceMs] = useState<number | null>(null);
  const [sessionIdleResetHours, setSessionIdleResetHours] = useState(DEFAULT_IDLE_RESET_HOURS);
  const [imageSelection, setImageSelection] = useState<{ threadId: string; messageId: string; artifactId: string }>();
  const [messages, setMessages] = useState<UiMessage[]>([]);
  const [draftInput, setDraftInput] = useState("");
  const [pendingAttachments, setPendingAttachments] = useState<AttachedImage[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [selectedAgent, setSelectedAgent] = useState<string | null>(null);
  const [selectedModel, setSelectedModel] = useState("");
  const [autoRoute, setAutoRoute] = useState(defaultAutoRoute);
  const [temporaryMode, setTemporaryMode] = useState(false);
  const [expiredPreviousThread, setExpiredPreviousThread] = useState<ChatThreadSummary | null>(null);
  const [threads, setThreads] = useState<ChatThreadSummary[]>([]);
  const [threadsLoading, setThreadsLoading] = useState(false);
  const attachmentGeneration = useRef(0);
  const trackedBlobUrlsRef = useRef<Set<string>>(new Set());
  const hydratedRef = useRef(false);

  const registerBlobUrl = useCallback((url?: string | null) => {
    if (url && url.startsWith("blob:")) {
      trackedBlobUrlsRef.current.add(url);
    }
  }, []);

  const revokeBlobUrl = useCallback((url?: string | null) => {
    if (!url || !url.startsWith("blob:")) return;
    if (trackedBlobUrlsRef.current.delete(url) && typeof URL !== "undefined" && typeof URL.revokeObjectURL === "function") {
      URL.revokeObjectURL(url);
    }
  }, []);

  const revokeAllBlobUrls = useCallback(() => {
    const urls = Array.from(trackedBlobUrlsRef.current);
    trackedBlobUrlsRef.current.clear();
    if (typeof URL !== "undefined" && typeof URL.revokeObjectURL === "function") {
      for (const url of urls) {
        URL.revokeObjectURL(url);
      }
    }
  }, []);

  useEffect(() => () => revokeAllBlobUrls(), [revokeAllBlobUrls]);

  const refreshThreads = useCallback(
    async (query?: string): Promise<ChatThreadSummary[]> => {
      if (!inTauri) return [];
      setThreadsLoading(true);
      try {
        const list = await listChatThreads({
          query: query ?? null,
          limit: 100,
          projectId: projectId ?? null,
        });
        if (!query?.trim()) setThreads(list);
        return list;
      } catch {
        return [];
      } finally {
        setThreadsLoading(false);
      }
    },
    [inTauri, projectId],
  );

  const resetCanvas = useCallback((keepExpired: ChatThreadSummary | null = null) => {
    attachmentGeneration.current += 1;
    revokeAllBlobUrls();
    setActiveThreadId(newId());
    setActiveThreadTitle(null);
    setIdleReferenceMs(null);
    setMessages([]);
    setImageSelection(undefined);
    setDraftInput("");
    setPendingAttachments([]);
    setError(null);
    setExpiredPreviousThread(keepExpired);
  }, [revokeAllBlobUrls]);

  const handleTurnStarted = useCallback(() => {
    if (!temporaryMode) {
      setExpiredPreviousThread(null);
      setIdleReferenceMs(Date.now());
    }
  }, [temporaryMode]);

  const handleTurnCompleted = useCallback(
    (persistedThreadId?: string | null) => {
      if (temporaryMode) return;
      if (persistedThreadId) setActiveThreadId(persistedThreadId);
      setIdleReferenceMs(Date.now());
      void refreshThreads();
    },
    [refreshThreads, temporaryMode],
  );

  const recentAssistantTurns = messages.filter(({ role }) => role === "assistant").slice(-4);
  const latestImage = recentAssistantTurns.reverse().find((message) => message.artifactId || message.variants?.length);
  const choseLatest = imageSelection?.threadId === activeThreadId && imageSelection.messageId === latestImage?.id;
  const activeArtifactId = choseLatest ? imageSelection?.artifactId : undefined;

  function selectActiveArtifact(messageId: string, artifactId: string) {
    if (messageId === latestImage?.id) setImageSelection({ threadId: activeThreadId, messageId, artifactId });
  }

  const applyApproval = useChatApprovals(activeThreadId, messages, setMessages, handleTurnCompleted, onApprovalSync);

  const { sending: isStreaming, stop, activity, clearActivity, submitPrompt, handleGenerateMoreVariants } =
    useChatRequests({
      conversationId: activeThreadId,
      projectId: scopedProjectId,
      activeArtifactId,
      messages,
      setMessages,
      setDraft: setDraftInput,
      attachedImages: pendingAttachments,
      setAttachedImages: setPendingAttachments,
      revokeBlobUrl,
      selectedAgent: selectedAgent ?? undefined,
      selectedModel,
      autoRoute,
      temporaryChat: temporaryMode,
      localOnlyActive,
      setError,
      onAfterSend,
      onTurnStarted: handleTurnStarted,
      onTurnCompleted: handleTurnCompleted,
    });

  useEffect(() => {
    if (!inTauri || !preferencesReady || hydratedRef.current) return;
    hydratedRef.current = true;
    let cancelled = false;
    void refreshThreads();
    if (defaultTemporaryChat) {
      setTemporaryMode(true);
      return;
    }
    void resolveActiveChatSession(projectId ?? null)
      .then((res) => {
        if (cancelled) return;
        setSessionIdleResetHours(res.sessionIdleResetHours);
        if (res.status === "resumed" && res.thread) {
          setActiveThreadId(res.thread.id);
          setActiveThreadTitle(res.thread.title);
          setIdleReferenceMs(res.thread.lastActivityAt * 1000);
          setMessages(res.messages.map(persistedMessageToUiMessage));
          setExpiredPreviousThread(null);
        } else if (res.status === "expired_reset") {
          resetCanvas(res.expiredPreviousThread);
        }
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [defaultTemporaryChat, inTauri, preferencesReady, projectId, refreshThreads, resetCanvas]);

  useChatIdleRollover({
    activeRoute,
    targetRoute: projectId ? "project" : "chat",
    enabled: inTauri && hydratedRef.current,
    sessionIdleResetHours,
    isStreaming,
    temporaryMode,
    hasDraft: draftInput.trim().length > 0 || pendingAttachments.length > 0,
    hasMessages: messages.length > 0,
    idleReferenceMs,
    activeThreadId,
    activeThreadTitle,
    messageCount: messages.length,
    selectedAgent,
    selectedModel,
    threads,
    onRollover: (prevSummary) => {
      clearActivity();
      resetCanvas(prevSummary);
      void refreshThreads();
    },
  });

  const startNewConversation = useCallback(() => {
    if (isStreaming) return;
    clearActivity();
    resetCanvas();
    void refreshThreads();
  }, [clearActivity, isStreaming, refreshThreads, resetCanvas]);

  const toggleTemporaryMode = useCallback(
    (next: boolean) => {
      if (isStreaming || next === temporaryMode) return;
      clearActivity();
      resetCanvas();
      setTemporaryMode(next);
    },
    [clearActivity, isStreaming, resetCanvas, temporaryMode],
  );

  const selectThread = useCallback(
    async (threadId: string) => {
      if (isStreaming || !inTauri) return;
      try {
        const detail = await getChatThread(threadId);
        if (!detail) return;
        attachmentGeneration.current += 1;
        revokeAllBlobUrls();
        clearActivity();
        setActiveThreadId(detail.thread.id);
        setActiveThreadTitle(detail.thread.title);
        setIdleReferenceMs(Date.now());
        setMessages(detail.messages.map(persistedMessageToUiMessage));
        setDraftInput("");
        setPendingAttachments([]);
        setError(null);
        setExpiredPreviousThread(null);
        if (temporaryMode) setTemporaryMode(false);
      } catch (err) {
        setError(String(err));
      }
    },
    [clearActivity, inTauri, isStreaming, revokeAllBlobUrls, temporaryMode],
  );

  const deleteThread = useCallback(
    async (threadId: string) => {
      if (!inTauri) return;
      try {
        await deleteChatThread(threadId);
        setThreads((prev) => prev.filter((t) => t.id !== threadId));
        if (activeThreadId === threadId && !isStreaming) {
          clearActivity();
          resetCanvas();
        }
        if (expiredPreviousThread?.id === threadId) {
          setExpiredPreviousThread(null);
        }
      } catch (err) {
        setError(String(err));
      }
    },
    [activeThreadId, clearActivity, expiredPreviousThread?.id, inTauri, isStreaming, resetCanvas],
  );

  return (
    <ChatSessionContext.Provider
      value={{
        activeThreadId, activeThreadTitle, sessionIdleResetHours,
        messages, applyApproval, activeArtifactId, selectActiveArtifact, draftInput, setDraftInput,
        pendingAttachments, setPendingAttachments, attachmentGeneration,
        registerBlobUrl, revokeBlobUrl,
        isStreaming, stop, activity, clearActivity, error, setError,
        selectedAgent, setSelectedAgent, selectedModel, setSelectedModel,
        autoRoute, setAutoRoute, temporaryMode, toggleTemporaryMode,
        expiredPreviousThread, threads, threadsLoading,
        refreshThreads, startNewConversation, selectThread, deleteThread,
        submitPrompt, handleGenerateMoreVariants,
      }}
    >
      {children}
    </ChatSessionContext.Provider>
  );
}

export function useChatSession(): ChatSessionContextValue {
  const ctx = useContext(ChatSessionContext);
  if (!ctx) throw new Error("useChatSession must be used inside ChatSessionProvider");
  return ctx;
}
