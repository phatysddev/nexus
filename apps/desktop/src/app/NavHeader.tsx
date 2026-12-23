import { PanelLeft } from "lucide-react";
import type { ReactNode } from "react";
import { NotificationBell } from "../components/notifications/NotificationBell";

interface NavHeaderProps {
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  middle?: ReactNode;
  menu?: ReactNode;
}

export function NavHeader({ sidebarOpen, onToggleSidebar, middle, menu }: NavHeaderProps) {
  return (
    <header data-tauri-drag-region className="relative z-20 flex h-[48px] shrink-0 items-center justify-between bg-canvas px-4">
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
      <div data-tauri-drag-region className="flex h-full min-w-0 flex-1 items-center justify-center">
        {middle}
      </div>
      <div className="flex items-center gap-1">
        <NotificationBell />
        {menu}
      </div>
    </header>
  );
}
