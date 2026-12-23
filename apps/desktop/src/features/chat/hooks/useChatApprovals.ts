import { useCallback, useEffect, type Dispatch, type SetStateAction } from "react";
import type { ApprovalDelivery, ToolCallTrace } from "../../../types";
import { getApprovalDeliveries, isTauriRuntime, subscribe } from "../api";
import type { UiMessage } from "../chat";

const awaitingApproval = (trace: ToolCallTrace) =>
  ["awaiting_approval", "approval_required", "pending"].includes(trace.status);

function mergeToolCalls(current: ToolCallTrace[], patch: ToolCallTrace[]) {
  // A polled receipt can carry an older snapshot than a delivery received live.
  return [...patch.map((trace, index) =>
    awaitingApproval(trace) && current[index] && !awaitingApproval(current[index])
      ? current[index] : trace), ...current.slice(patch.length)];
}

function applyDelivery(message: UiMessage, result: ApprovalDelivery): UiMessage {
  if (!message.pendingApprovals?.some(({ id }) => id === result.approvalId)) return message;
  const variants = result.artifacts.map((artifact) => ({
    ...artifact,
    imageDataUrl: artifact.imageDataUrl ?? "",
    revisedPrompt: null,
  }));
  return {
    ...message,
    ...result.messagePatch,
    ...(result.messagePatch?.toolCalls && {
      toolCalls: mergeToolCalls(message.toolCalls ?? [], result.messagePatch.toolCalls),
    }),
    pendingApprovals: message.pendingApprovals.filter(({ id }) => id !== result.approvalId),
    approvalOutcomes: [...(message.approvalOutcomes ?? []), result],
    goalResult: message.goalResult?.pendingApproval?.id === result.approvalId
      ? { ...message.goalResult, pendingApproval: null } : message.goalResult,
    ...(variants.length > 0 && { variants }),
    ...(result.messagePatch?.content === undefined &&
      (variants.length > 0 || result.executionCostUsd != null) && { content: result.summaryText }),
  };
}

export function useChatApprovals(
  threadId: string,
  messages: UiMessage[],
  setMessages: Dispatch<SetStateAction<UiMessage[]>>,
  onResolved: (threadId?: string | null) => void,
  refreshApprovals: () => Promise<void>,
) {
  const pendingKey = messages.flatMap((message) => message.pendingApprovals?.map(({ id }) => id) ?? [])
    .slice(0, 64).join(",");

  const apply = useCallback((delivery: ApprovalDelivery) => {
    if (delivery.origin === "autonomous") return;
    if (delivery.threadId && delivery.threadId !== threadId) return;
    setMessages((previous) => previous.some((message) =>
      message.pendingApprovals?.some(({ id }) => id === delivery.approvalId))
      ? previous.map((message) => applyDelivery(message, delivery))
      : previous);
    if (delivery.threadId === threadId) onResolved();
  }, [onResolved, setMessages, threadId]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    return subscribe("approval:resolved", apply);
  }, [apply]);

  useEffect(() => {
    if (!isTauriRuntime() || !pendingKey) return;
    let cancelled = false;
    let timer: number | undefined;
    const ids = pendingKey.split(",").map(Number);
    async function poll() {
      try {
        const deliveries = await getApprovalDeliveries(ids);
        if (!cancelled && deliveries.length > 0) {
          deliveries.forEach(apply);
          void refreshApprovals();
        }
      } catch {
        // Retry on the next interval or desktop event.
      } finally {
        if (!cancelled) timer = window.setTimeout(() => void poll(), 2000);
      }
    }
    void poll();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [apply, pendingKey, refreshApprovals]);
  return apply;
}
