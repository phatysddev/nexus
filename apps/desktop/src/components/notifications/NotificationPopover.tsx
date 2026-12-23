import { useEffect, type RefObject } from "react";
import { CheckCircle2, ShieldCheck } from "lucide-react";
import { ScopedApprovalModal } from "../../features/approvals/components/ScopedApprovalModal";
import { NotificationItem } from "./NotificationItem";
import { useNotifications } from "./NotificationsContext";

interface NotificationPopoverProps {
  containerRef: RefObject<HTMLDivElement | null>;
  triggerRef: RefObject<HTMLButtonElement | null>;
}

export function NotificationPopover({
  containerRef,
  triggerRef,
}: NotificationPopoverProps) {
  const {
    open,
    tab,
    setTab,
    focusedApprovalId,
    pendingItems,
    historyItems,
    pendingCount,
    loading,
    resolvingId,
    error,
    scopedTarget,
    setScopedTarget,
    closeNotifications,
    handleDecision,
    openPrivacySettings,
  } = useNotifications();

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      const target = event.target as Element | null;
      if (target?.closest?.("[data-nexus-portal]") || target?.closest?.('[role="dialog"]')) {
        return;
      }
      if (!containerRef.current?.contains(target)) {
        closeNotifications();
      }
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      if (scopedTarget) return;
      event.preventDefault();
      closeNotifications();
      triggerRef.current?.focus();
    }
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open, scopedTarget, closeNotifications, containerRef, triggerRef]);

  if (!open) return null;

  const list = tab === "pending" ? pendingItems : historyItems;

  return (
    <>
      <div
        id="notifications-popover"
        role="dialog"
        aria-modal="false"
        aria-label="Notifications and autonomous approvals"
        className="absolute right-0 top-full z-40 mt-2 flex max-h-[76vh] w-[420px] max-w-[calc(100vw-24px)] flex-col overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--surface-glass)] shadow-[var(--shadow-popover)] backdrop-blur-xl"
      >
        {/* Header */}
        <div className="flex items-center justify-between gap-2 border-b border-border-subtle px-4 py-3">
          <div className="flex items-center gap-3">
            <h2 className="text-[13px] font-semibold text-primary">Notifications</h2>
            <div
              role="tablist"
              aria-label="Notification filter"
              className="flex items-center gap-0.5 rounded-lg border border-border-subtle bg-canvas p-0.5"
            >
              <button
                type="button"
                role="tab"
                aria-selected={tab === "pending"}
                onClick={() => setTab("pending")}
                className={`inline-flex items-center gap-1.5 rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors ${
                  tab === "pending"
                    ? "bg-surface-elevated text-primary"
                    : "text-muted hover:text-secondary"
                }`}
              >
                <span>Pending</span>
                <span className="font-mono text-[10px] tabular-nums text-amber">
                  {pendingCount}
                </span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={tab === "history"}
                onClick={() => setTab("history")}
                className={`rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors ${
                  tab === "history"
                    ? "bg-surface-elevated text-primary"
                    : "text-muted hover:text-secondary"
                }`}
              >
                History
              </button>
            </div>
          </div>

          <button
            type="button"
            onClick={openPrivacySettings}
            title="Approval rules & audit log"
            aria-label="Approval rules & audit log"
            className="flex h-7 w-7 items-center justify-center rounded-lg text-muted transition-colors hover:bg-surface-elevated hover:text-primary"
          >
            <ShieldCheck className="h-4 w-4" strokeWidth={1.75} />
          </button>
        </div>

        {/* Error banner */}
        {error && (
          <div
            role="alert"
            className="border-b border-danger/30 bg-danger-bg px-4 py-2 text-[11px] text-danger"
          >
            {error}
          </div>
        )}

        {/* Body */}
        <div className="min-h-0 flex-1 overflow-y-auto">
          {loading && list.length === 0 ? (
            <div className="px-4 py-10 text-center text-xs text-muted">
              Loading notifications…
            </div>
          ) : list.length === 0 ? (
            <div className="flex flex-col items-center justify-center px-6 py-10 text-center">
              <CheckCircle2
                className="mb-2 h-6 w-6 text-muted"
                strokeWidth={1.75}
                aria-hidden
              />
              <p className="text-[13px] font-medium text-primary">
                {tab === "pending" ? "All caught up" : "No history yet"}
              </p>
              <p className="mt-1 max-w-[280px] text-[11px] leading-relaxed text-muted">
                {tab === "pending"
                  ? "Autonomous approval requests from scheduled jobs and background runs will appear here."
                  : "Resolved autonomous approvals will be recorded here for quick review."}
              </p>
            </div>
          ) : (
            <div className="divide-y divide-[var(--border-subtle)]">
              {list.map((item) => (
                <NotificationItem
                  key={item.id}
                  item={item}
                  mode={tab}
                  focused={item.id === focusedApprovalId}
                  resolving={resolvingId === item.id}
                  onDecision={(id, decision, strategy) =>
                    handleDecision(id, decision, strategy)
                  }
                  onOpenScoped={(target) => setScopedTarget(target)}
                />
              ))}
            </div>
          )}
        </div>
      </div>

      {scopedTarget && (
        <ScopedApprovalModal
          key={scopedTarget.id}
          model={{
            activeItem: scopedTarget,
            resolving: resolvingId === scopedTarget.id,
            handleDecision: (decision, strategy, scopedConfig) =>
              handleDecision(scopedTarget.id, decision, strategy, scopedConfig),
          }}
          onClose={() => setScopedTarget(null)}
        />
      )}
    </>
  );
}
