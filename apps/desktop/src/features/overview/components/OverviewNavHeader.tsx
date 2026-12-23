import { Bot, CheckSquare, Menu, MessageSquarePlus, PanelLeft, RefreshCw } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { NotificationBell } from "../../../components/notifications/NotificationBell";
import { StatusPill, Switch } from "../../../components/ui";
import { type OverviewModel } from "../hooks/useOverview";

const actionRow =
  "flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium text-primary transition-colors hover:bg-surface-elevated";

export function OverviewNavHeader({ model }: { model: OverviewModel }) {
  const [open, setOpen] = useState(false);
  const container = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      if (!(event.target instanceof Element) || event.target.closest("[data-nexus-portal]")) return;
      if (!container.current?.contains(event.target)) setOpen(false);
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      event.preventDefault();
      setOpen(false);
      trigger.current?.focus();
    }
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  function run(callback: () => void) {
    setOpen(false);
    trigger.current?.focus();
    callback();
  }

  return (
    <header className="relative z-20 flex h-[48px] shrink-0 items-center justify-between bg-canvas px-4">
      <button
        type="button"
        aria-label="Toggle sidebar"
        aria-controls="app-sidebar"
        aria-expanded={model.sidebarOpen}
        onClick={model.onToggleSidebar}
        className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
      >
        <PanelLeft className="h-4 w-4" strokeWidth={1.75} />
      </button>

      <div className="flex items-center gap-1">
        <NotificationBell />
        <div ref={container} className="relative shrink-0">
          <button
            ref={trigger}
            type="button"
            aria-label="Overview options"
            aria-haspopup="dialog"
            aria-controls="overview-options"
            aria-expanded={open}
            onClick={() => setOpen((prev) => !prev)}
            className={`relative flex h-8 w-8 items-center justify-center rounded-lg transition-colors ${
              open
                ? "bg-surface-elevated text-primary"
                : "text-secondary hover:bg-surface-elevated hover:text-primary"
            }`}
          >
            <Menu className="size-4" strokeWidth={1.75} />
          </button>

          {open && (
            <div
              id="overview-options"
              role="dialog"
              aria-label="Overview options"
              className="popover-surface absolute right-0 top-full mt-2 max-h-[calc(100vh-64px)] w-[272px] max-w-[calc(100vw-32px)] overflow-y-auto rounded-2xl border border-border-subtle"
            >
              <div className="space-y-0.5 p-2.5">
                <button type="button" className={actionRow} onClick={() => run(() => void model.refresh())}>
                  <RefreshCw className="size-4 text-secondary" strokeWidth={1.75} />
                  <span>Refresh overview</span>
                </button>
                <button type="button" className={actionRow} onClick={() => run(() => model.onOpenChat())}>
                  <MessageSquarePlus className="size-4 text-mint" strokeWidth={1.75} />
                  <span>New chat</span>
                </button>
                <button type="button" className={actionRow} onClick={() => run(model.onOpenTasks)}>
                  <CheckSquare className="size-4 text-secondary" strokeWidth={1.75} />
                  <span>New task</span>
                </button>
                <button type="button" className={actionRow} onClick={() => run(model.onOpenAgents)}>
                  <Bot className="size-4 text-secondary" strokeWidth={1.75} />
                  <span>Create agent</span>
                </button>
              </div>

              {model.hasMockCalendar && (
                <div className="border-t border-border-subtle px-3.5 py-2.5">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-medium text-primary">
                      Show mock calendar events
                    </span>
                    <Switch
                      checked={model.showMockCalendar}
                      label="Show mock calendar events"
                      hideLabel
                      onChange={model.setShowMockCalendar}
                    />
                  </div>
                </div>
              )}

              <div className="space-y-2 border-t border-border-subtle bg-surface-recessed px-3.5 py-3">
                <div className="flex items-center justify-between gap-2 text-[11px]">
                  <span className="flex items-center gap-2 font-medium text-primary">
                    <span
                      aria-hidden="true"
                      className={`size-2 shrink-0 rounded-full ${
                        model.runtimeOnline ? "bg-mint" : "bg-danger"
                      }`}
                    />
                    Local Runtime · {model.runtimeOnline ? "Running" : "Offline"}
                  </span>
                  <StatusPill
                    tone={model.localOnlyActive ? "mint" : "neutral"}
                    label={model.localOnlyActive ? "Local-only" : "Cloud + Local"}
                  />
                </div>
                <button
                  type="button"
                  onClick={() => run(() => model.onOpenSettings())}
                  className="rounded-sm text-[11px] font-medium text-secondary underline-offset-2 hover:text-primary hover:underline"
                >
                  Settings
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
    </header>
  );
}
