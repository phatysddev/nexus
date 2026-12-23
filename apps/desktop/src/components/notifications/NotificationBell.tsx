import { useRef } from "react";
import { Bell } from "lucide-react";
import { NotificationPopover } from "./NotificationPopover";
import { useNotifications } from "./NotificationsContext";

export function NotificationBell() {
  const { open, pendingCount, toggleNotifications } = useNotifications();
  const containerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const badgeLabel = pendingCount > 9 ? "9+" : String(pendingCount);

  return (
    <div ref={containerRef} className="relative">
      <button
        ref={triggerRef}
        type="button"
        aria-label={
          pendingCount > 0
            ? `Notifications (${pendingCount} pending autonomous approvals)`
            : "Notifications"
        }
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls="notifications-popover"
        onClick={toggleNotifications}
        className={`relative flex h-8 w-8 items-center justify-center rounded-lg transition-colors ${
          open
            ? "bg-surface-elevated text-primary"
            : pendingCount > 0
              ? "text-secondary hover:bg-surface-elevated hover:text-primary"
              : "text-muted hover:bg-surface-elevated hover:text-primary"
        }`}
      >
        <Bell className="h-4 w-4" strokeWidth={1.75} />
        {pendingCount > 0 && (
          <span
            aria-hidden
            className="pointer-events-none absolute -right-0.5 -top-0.5 inline-flex h-4 min-w-[16px] items-center justify-center rounded-full bg-[var(--status-amber)] px-1 font-mono text-[10px] font-semibold leading-none tabular-nums text-[var(--status-amber-text)]"
          >
            {badgeLabel}
          </span>
        )}
      </button>

      <NotificationPopover containerRef={containerRef} triggerRef={triggerRef} />
    </div>
  );
}
