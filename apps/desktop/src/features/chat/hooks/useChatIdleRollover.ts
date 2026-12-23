import { useEffect, useRef } from "react";
import type { RouteId } from "../../../app/routes";
import type { ChatThreadSummary } from "../../../types";

export function useChatIdleRollover({
  activeRoute,
  targetRoute = "chat",
  enabled,
  sessionIdleResetHours,
  isStreaming,
  temporaryMode,
  hasDraft,
  hasMessages,
  idleReferenceMs,
  activeThreadId,
  activeThreadTitle,
  messageCount,
  selectedAgent,
  selectedModel,
  threads,
  onRollover,
}: {
  activeRoute: RouteId;
  targetRoute?: RouteId;
  enabled: boolean;
  sessionIdleResetHours: number;
  isStreaming: boolean;
  temporaryMode: boolean;
  hasDraft: boolean;
  hasMessages: boolean;
  idleReferenceMs: number | null;
  activeThreadId: string;
  activeThreadTitle: string | null;
  messageCount: number;
  selectedAgent: string | null;
  selectedModel: string;
  threads: ChatThreadSummary[];
  onRollover: (previousThread: ChatThreadSummary) => void;
}) {
  const prevRouteRef = useRef<RouteId>(activeRoute);
  const checkRef = useRef<() => void>(() => {});

  checkRef.current = () => {
    if (
      !enabled ||
      sessionIdleResetHours <= 0 ||
      isStreaming ||
      temporaryMode ||
      hasDraft ||
      !hasMessages ||
      idleReferenceMs === null
    ) {
      return;
    }
    const thresholdMs = sessionIdleResetHours * 3_600_000;
    if (Date.now() - idleReferenceMs < thresholdMs) return;
    const prevSummary =
      threads.find((t) => t.id === activeThreadId) ?? {
        id: activeThreadId,
        title: activeThreadTitle ?? "Previous conversation",
        createdAt: Math.floor(idleReferenceMs / 1000),
        updatedAt: Math.floor(idleReferenceMs / 1000),
        lastActivityAt: Math.floor(idleReferenceMs / 1000),
        messageCount,
        lastAgentId: selectedAgent,
        lastModelId: selectedModel || null,
        isArchived: false,
      };
    onRollover(prevSummary);
  };

  useEffect(() => {
    const onFocus = () => checkRef.current();
    const onVisibility = () => {
      if (document.visibilityState === "visible") checkRef.current();
    };
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);

  useEffect(() => {
    const prev = prevRouteRef.current;
    prevRouteRef.current = activeRoute;
    if (prev !== targetRoute && activeRoute === targetRoute) {
      checkRef.current();
    }
  }, [activeRoute, targetRoute]);
}
