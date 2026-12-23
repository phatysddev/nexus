import { NavHeader } from "../../../app/NavHeader";
import type { AgentsModel } from "../hooks/useAgents";

export function AgentsHeader({ model }: { model: AgentsModel }) {
  return <NavHeader sidebarOpen={model.sidebarOpen} onToggleSidebar={model.onToggleSidebar} />;
}
