import { PanelLeft } from "lucide-react";
import { NotificationBell } from "../../../components/notifications/NotificationBell";
import type { AgentsModel } from "../hooks/useAgents";
import { AgentsOptions } from "./AgentsOptions";

export function AgentsSidebarToggle({ model }: { model: Pick<AgentsModel, "sidebarOpen" | "onToggleSidebar"> }) {
  return (
    <button type="button" aria-label="Toggle sidebar" aria-controls="app-sidebar"
      aria-expanded={model.sidebarOpen} onClick={model.onToggleSidebar}
      className="flex h-8 w-8 items-center justify-center rounded-lg text-secondary transition-colors hover:bg-surface-elevated hover:text-primary">
      <PanelLeft className="h-4 w-4" strokeWidth={1.75} />
    </button>
  );
}

export function AgentsHeader({ model }: { model: AgentsModel }) {
  return (
    <header className="relative z-20 flex h-[48px] shrink-0 items-center justify-between bg-canvas px-4">
      <AgentsSidebarToggle model={model} />
      <div className="flex items-center gap-1">
        <NotificationBell />
        <AgentsOptions model={model} />
      </div>
    </header>
  );
}
