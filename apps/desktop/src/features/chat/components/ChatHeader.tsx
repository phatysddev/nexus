import { useEffect, useRef, useState } from "react";
import { Menu, PanelLeft } from "lucide-react";
import { NotificationBell } from "../../../components/notifications/NotificationBell";
import type { ChatViewProps } from "../chat";
import type { ChatModel } from "../hooks/useChat";
import { ChatHistoryPopoverView } from "./ChatHistoryPopoverView";
import { ChatMenuPopoverView } from "./ChatMenuPopoverView";

type PopoverView = "menu" | "history";

export function ChatHeader({
  model,
  sidebarOpen,
  onToggleSidebar,
  runtimeOnline,
  onOpenSettings,
}: Pick<
  ChatViewProps,
  "sidebarOpen" | "onToggleSidebar" | "runtimeOnline" | "onOpenSettings"
> & { model: ChatModel }) {
  const [open, setOpen] = useState(false);
  const [popoverView, setPopoverView] = useState<PopoverView>("menu");
  const containerRef = useRef<HTMLDivElement>(null);
  const menuButtonRef = useRef<HTMLButtonElement>(null);
  const { temporaryChat, refreshThreads } = model;

  function closePopover() {
    setOpen(false);
    setPopoverView("menu");
  }

  useEffect(() => {
    if (!open) {
      setPopoverView("menu");
      return;
    }
    void refreshThreads();
    function onPointerDown(event: PointerEvent) {
      const target = event.target as Element | null;
      if (target?.closest?.("[data-nexus-portal]")) return;
      if (!containerRef.current?.contains(target)) {
        setOpen(false);
        setPopoverView("menu");
      }
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (popoverView === "history") {
        setPopoverView("menu");
      } else {
        setOpen(false);
        menuButtonRef.current?.focus();
      }
    }
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open, popoverView, refreshThreads]);

  return (
    <header className="relative z-20 flex h-[48px] shrink-0 items-center justify-between bg-canvas px-4">
      <button
        type="button"
        aria-label="Toggle sidebar"
        aria-controls="app-sidebar"
        aria-expanded={sidebarOpen}
        onClick={onToggleSidebar}
        className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
      >
        <PanelLeft className="h-4 w-4" strokeWidth={1.75} />
      </button>

      <div className="flex items-center gap-1">
        <NotificationBell />
        <div ref={containerRef} className="relative">
          <button
            ref={menuButtonRef}
            type="button"
            aria-label="Chat options"
            aria-haspopup="dialog"
            aria-expanded={open}
            aria-controls="chat-options"
            onClick={() => (open ? closePopover() : setOpen(true))}
            className={`relative flex h-8 w-8 items-center justify-center rounded-lg transition-colors ${
              open
                ? "bg-surface-elevated text-primary"
                : "text-secondary hover:bg-surface-elevated hover:text-primary"
            }`}
          >
            <Menu className="h-4 w-4" strokeWidth={1.75} />
            {temporaryChat && (
              <span className="absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full bg-amber" />
            )}
          </button>

          {open && (
            <div
              id="chat-options"
              role="dialog"
              aria-label={popoverView === "history" ? "Conversation history" : "Chat options"}
              className="popover-surface absolute right-0 top-full mt-2 flex max-h-[calc(100vh-64px)] w-[312px] max-w-[calc(100vw-32px)] flex-col overflow-hidden rounded-2xl border border-border-subtle"
            >
              {popoverView === "history" ? (
                <ChatHistoryPopoverView
                  model={model}
                  onBack={() => setPopoverView("menu")}
                  onClose={closePopover}
                />
              ) : (
                <ChatMenuPopoverView
                  model={model}
                  runtimeOnline={runtimeOnline}
                  onOpenHistory={() => {
                    void refreshThreads();
                    setPopoverView("history");
                  }}
                  onOpenSettings={onOpenSettings}
                  onClose={closePopover}
                />
              )}
            </div>
          )}
        </div>
      </div>
    </header>
  );
}
