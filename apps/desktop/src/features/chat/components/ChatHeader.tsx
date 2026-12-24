import { useEffect, useRef, useState } from "react";
import { Menu } from "lucide-react";
import { NavHeader } from "../../../app/NavHeader";
import type { ChatViewProps } from "../chat";
import type { ChatModel } from "../hooks/useChat";
import { ChatAdvancedPopoverView } from "./ChatAdvancedPopoverView";
import { ChatHistoryPopoverView } from "./ChatHistoryPopoverView";
import { ChatMenuPopoverView } from "./ChatMenuPopoverView";

type PopoverView = "main" | "history" | "advanced";

export function ChatHeader({
  model,
  sidebarOpen,
  onToggleSidebar,
  runtimeOnline,
  onOpenSettings,
  onRefreshAgents,
}: Pick<
  ChatViewProps,
  "sidebarOpen" | "onToggleSidebar" | "runtimeOnline" | "onOpenSettings"
> & { model: ChatModel; onRefreshAgents: () => Promise<void> }) {
  const [open, setOpen] = useState(false);
  const [popoverView, setPopoverView] = useState<PopoverView>("main");
  const containerRef = useRef<HTMLDivElement>(null);
  const menuButtonRef = useRef<HTMLButtonElement>(null);
  const { temporaryChat, refreshThreads } = model;

  function closePopover() {
    setOpen(false);
    setPopoverView("main");
  }

  useEffect(() => {
    if (!open) {
      setPopoverView("main");
      return;
    }
    void refreshThreads();
    function onPointerDown(event: PointerEvent) {
      const target = event.target as Element | null;
      if (target?.closest?.("[data-nexus-portal]")) return;
      if (!containerRef.current?.contains(target)) {
        setOpen(false);
        setPopoverView("main");
      }
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      if (popoverView !== "main") {
        setPopoverView("main");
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

  const dialogLabel =
    popoverView === "history"
      ? "Conversation history"
      : popoverView === "advanced"
        ? "Advanced chat options"
        : "Chat options";

  return (
    <NavHeader
      sidebarOpen={sidebarOpen}
      onToggleSidebar={onToggleSidebar}
      left={temporaryChat && (
        <span className="truncate text-xs text-amber" title="Note and task writes are disabled in this chat.">
          Temporary Chat
        </span>
      )}
      menu={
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
              aria-label={dialogLabel}
              className={`popover-surface absolute right-0 top-full mt-2 flex max-h-[calc(100vh-64px)] max-w-[calc(100vw-32px)] flex-col overflow-hidden rounded-2xl border border-border-subtle ${
                popoverView === "main" ? "w-[264px]" : "w-[304px]"
              }`}
            >
              {popoverView === "history" ? (
                <ChatHistoryPopoverView
                  model={model}
                  onBack={() => setPopoverView("main")}
                  onClose={closePopover}
                />
              ) : popoverView === "advanced" ? (
                <ChatAdvancedPopoverView
                  model={model}
                  runtimeOnline={runtimeOnline}
                  onBack={() => setPopoverView("main")}
                  onOpenSettings={onOpenSettings}
                  onClose={closePopover}
                />
              ) : (
                <ChatMenuPopoverView
                  model={model}
                  onOpenHistory={() => {
                    void refreshThreads();
                    setPopoverView("history");
                  }}
                  onOpenAdvanced={() => {
                    setPopoverView("advanced");
                    void onRefreshAgents().catch(() => {});
                  }}
                  onClose={closePopover}
                />
              )}
            </div>
          )}
        </div>
      }
    />
  );
}
