import { useCallback, useEffect, useMemo, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import {
  type ApprovalDecision,
  type ApprovalRecord,
  type ApprovalResolutionResult,
  type RiskLevel,
  type ScopedApprovalConfigInput,
} from "../../../types";
import { isTauriRuntime, listApprovals, resolveApproval } from "../api";
import { type ApprovalsViewProps, parsePayload } from "../approvals";

export function useApprovals({ onResolved, onOpenOverview }: ApprovalsViewProps) {
  const toast = useToast();
  const inTauri = isTauriRuntime();
  const [tab, setTab] = useState<"pending" | "history">("pending");
  const [riskFilter, setRiskFilter] = useState<"all" | RiskLevel>("all");
  const [search, setSearch] = useState("");
  const [items, setItems] = useState<ApprovalRecord[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [loading, setLoading] = useState(inTauri);
  const [resolving, setResolving] = useState(false);
  const [scopedModalOpen, setScopedModalOpen] = useState(false);
  const [feedback, setFeedback] = useState<ApprovalResolutionResult | null>(
    null,
  );
  const [error, setError] = useState<string | null>(null);

  const loadList = useCallback(async () => {
    if (!inTauri) {
      setItems([]);
      setLoading(false);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list = await listApprovals("all");
      setItems(list);
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void loadList();
  }, [loadList]);

  const pendingCount = useMemo(
    () => items.filter((a) => a.status === "pending").length,
    [items],
  );
  const historyCount = items.length - pendingCount;

  const filteredItems = useMemo(() => {
    const q = search.trim().toLowerCase();
    return items.filter((item) => {
      const isPending = item.status === "pending";
      if (tab === "pending" && !isPending) return false;
      if (tab === "history" && isPending) return false;
      if (riskFilter !== "all" && item.riskLevel !== riskFilter) return false;
      if (!q) return true;
      return (
        item.actionLabel.toLowerCase().includes(q) ||
        item.agentId.toLowerCase().includes(q) ||
        item.destination.toLowerCase().includes(q) ||
        item.runId.toLowerCase().includes(q) ||
        item.toolName.toLowerCase().includes(q)
      );
    });
  }, [items, tab, riskFilter, search]);

  const activeItem =
    filteredItems.find((a) => a.id === selectedId) ?? filteredItems[0] ?? null;

  const parsedPayload = useMemo(
    () => (activeItem ? parsePayload(activeItem.payloadJson) : null),
    [activeItem],
  );

  async function handleDecision(
    decision: ApprovalDecision,
    strategy?: import("../../../types").WorktreeStrategy,
    scopedConfig?: ScopedApprovalConfigInput | null,
  ) {
    if (!activeItem || !inTauri) return;
    setResolving(true);
    setError(null);
    setFeedback(null);
    try {
      const res = await resolveApproval(
        activeItem.id,
        decision,
        strategy,
        scopedConfig ?? null,
      );
      setScopedModalOpen(false);
      setFeedback(res);
      if (res.approval.status === "failed") {
        toast.error(res.approval.executionError ?? "Execution failed");
      } else {
        toast.success(decision === "deny" ? "Action denied" : "Action approved");
      }
      await loadList();
      await onResolved();
    } catch (e) {
      const message = String(e);
      setError(message);
      toast.error(message);
      await loadList();
      await onResolved();
    } finally {
      setResolving(false);
    }
  }

  return {
    tab, setTab, riskFilter, setRiskFilter,
    search, setSearch, setSelectedId, loading,
    resolving, scopedModalOpen, setScopedModalOpen,
    setFeedback, feedback, error,
    loadList, pendingCount, historyCount, filteredItems,
    activeItem, parsedPayload, handleDecision, onOpenOverview,
  };
}

export type ApprovalsModel = ReturnType<typeof useApprovals>;
