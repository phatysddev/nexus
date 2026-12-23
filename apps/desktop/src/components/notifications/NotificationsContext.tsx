import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { useToast } from "../../app/ToastProvider";
import { redactSecrets } from "../../lib/redact";
import {
  getPendingAutonomousCount,
  isTauriRuntime,
  listApprovals,
  resolveApproval,
  subscribe,
} from "../../lib/tauri";
import type {
  ApprovalDecision,
  ApprovalRecord,
  ScopedApprovalConfigInput,
  WorktreeStrategy,
} from "../../types";

export type NotificationTab = "pending" | "history";

export interface NotificationsContextValue {
  open: boolean;
  tab: NotificationTab;
  setTab: (tab: NotificationTab) => void;
  focusedApprovalId: number | null;
  items: ApprovalRecord[];
  pendingItems: ApprovalRecord[];
  historyItems: ApprovalRecord[];
  pendingCount: number;
  loading: boolean;
  resolvingId: number | null;
  error: string | null;
  scopedTarget: ApprovalRecord | null;
  setScopedTarget: (item: ApprovalRecord | null) => void;
  openNotifications: (approvalId?: number) => void;
  closeNotifications: () => void;
  toggleNotifications: () => void;
  refresh: () => Promise<void>;
  handleDecision: (
    id: number,
    decision: ApprovalDecision,
    strategy?: WorktreeStrategy,
    scopedConfig?: ScopedApprovalConfigInput | null,
  ) => Promise<void>;
  openPrivacySettings: () => void;
}

const NotificationsContext = createContext<NotificationsContextValue | null>(null);

interface NotificationsProviderProps {
  children: ReactNode;
  isSettings: boolean;
  onApprovalSync?: () => Promise<void>;
  onOpenPrivacySettings: () => void;
}

export function NotificationsProvider({
  children,
  isSettings,
  onApprovalSync,
  onOpenPrivacySettings,
}: NotificationsProviderProps) {
  const toast = useToast();
  const inTauri = isTauriRuntime();
  const [open, setOpen] = useState(false);
  const [tab, setTab] = useState<NotificationTab>("pending");
  const [focusedApprovalId, setFocusedApprovalId] = useState<number | null>(null);
  const [items, setItems] = useState<ApprovalRecord[]>([]);
  const [pendingCount, setPendingCount] = useState(0);
  const [loading, setLoading] = useState(false);
  const [resolvingId, setResolvingId] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [scopedTarget, setScopedTarget] = useState<ApprovalRecord | null>(null);

  const openRef = useRef(open);
  openRef.current = open;

  const refresh = useCallback(async () => {
    if (!inTauri) {
      setItems([]);
      setPendingCount(0);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const [list, count] = await Promise.all([
        listApprovals("all", "autonomous"),
        getPendingAutonomousCount(),
      ]);
      const autonomousOnly = list.filter((item) => item.origin === "autonomous");
      setItems(autonomousOnly);
      setPendingCount(count);
    } catch (e) {
      setError(redactSecrets(String(e)));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    if (!inTauri) return;
    void refresh();
    const unlistenCreated = subscribe("approval:created", (payload) => {
      if (payload.origin !== "autonomous") return;
      void refresh();
      if (!openRef.current) {
        toast.success(`Approval needed: ${redactSecrets(payload.actionLabel)}`);
      }
    });
    const unlistenResolved = subscribe("approval:resolved", (payload) => {
      if (payload.origin === "chat_inline") return;
      void refresh();
    });
    return () => {
      unlistenCreated();
      unlistenResolved();
    };
  }, [inTauri, refresh, toast]);

  useEffect(() => {
    if (isSettings && open) {
      setOpen(false);
      setScopedTarget(null);
    }
  }, [isSettings, open]);

  const openNotifications = useCallback((approvalId?: number) => {
    setTab("pending");
    setFocusedApprovalId(approvalId ?? null);
    setOpen(true);
    void refresh();
  }, [refresh]);

  const closeNotifications = useCallback(() => {
    setOpen(false);
    setScopedTarget(null);
    setFocusedApprovalId(null);
  }, []);

  const toggleNotifications = useCallback(() => {
    if (openRef.current) closeNotifications();
    else openNotifications();
  }, [closeNotifications, openNotifications]);

  const handleDecision = useCallback(
    async (
      id: number,
      decision: ApprovalDecision,
      strategy?: WorktreeStrategy,
      scopedConfig?: ScopedApprovalConfigInput | null,
    ) => {
      if (!inTauri) return;
      setResolvingId(id);
      setError(null);
      try {
        const res = await resolveApproval(id, decision, strategy, scopedConfig ?? null);
        setScopedTarget(null);
        if (res.approval.status === "failed") {
          toast.error(redactSecrets(res.approval.executionError ?? "Execution failed"));
        } else if (res.approval.status === "emergency_stopped") {
          toast.error("Action halted by Emergency Stop");
        } else {
          toast.success(decision === "deny" ? "Action denied" : "Action approved");
        }
        await refresh();
        await onApprovalSync?.();
      } catch (e) {
        const message = redactSecrets(String(e));
        setError(message);
        toast.error(message);
        await refresh();
        await onApprovalSync?.();
      } finally {
        setResolvingId(null);
      }
    },
    [inTauri, onApprovalSync, refresh, toast],
  );

  const openPrivacySettings = useCallback(() => {
    closeNotifications();
    onOpenPrivacySettings();
  }, [closeNotifications, onOpenPrivacySettings]);

  const pendingItems = useMemo(() => items.filter((item) => item.status === "pending"), [items]);
  const historyItems = useMemo(() => items.filter((item) => item.status !== "pending"), [items]);

  const value = useMemo<NotificationsContextValue>(
    () => ({
      open, tab, setTab, focusedApprovalId, items, pendingItems, historyItems,
      pendingCount, loading, resolvingId, error, scopedTarget, setScopedTarget,
      openNotifications, closeNotifications, toggleNotifications, refresh,
      handleDecision, openPrivacySettings,
    }),
    [
      open, tab, focusedApprovalId, items, pendingItems, historyItems,
      pendingCount, loading, resolvingId, error, scopedTarget,
      openNotifications, closeNotifications, toggleNotifications, refresh,
      handleDecision, openPrivacySettings,
    ],
  );

  return (
    <NotificationsContext.Provider value={value}>
      {children}
    </NotificationsContext.Provider>
  );
}

export function useNotifications(): NotificationsContextValue {
  const ctx = useContext(NotificationsContext);
  if (!ctx) {
    throw new Error("useNotifications must be used inside NotificationsProvider");
  }
  return ctx;
}
