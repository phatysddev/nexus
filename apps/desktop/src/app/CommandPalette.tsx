import { useEffect, useRef, useState } from "react";
import { Folder, OctagonX, Plus, Search, ShieldAlert, Sparkles } from "lucide-react";
import { Modal } from "../components/ui";
import type { AgentSummary, Project } from "../types";
import type { RouteId, SettingsSection } from "./routes";

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  agents: AgentSummary[];
  projects: Project[];
  pendingApprovals: number;
  onNavigate: (route: RouteId) => void;
  onSelectProject: (projectId: string) => void;
  onOpenCreateProject: () => void;
  onOpenNotifications: (approvalId?: number) => void;
  onOpenSettings: (section?: SettingsSection) => void;
  onQuickAsk: (prompt: string, agentName?: string) => void;
  onEmergencyStop: () => void;
}

const QUICK_ROUTES: Array<{ id: RouteId; label: string }> = [
  { id: "overview", label: "Go to Overview" },
  { id: "chat", label: "Go to Chat" },
  { id: "agents", label: "Go to Agents" },
  { id: "tasks", label: "Go to Tasks" },
  { id: "knowledge", label: "Go to Knowledge" },
];

export function CommandPalette({
  open,
  onClose,
  agents,
  projects,
  pendingApprovals,
  onNavigate,
  onSelectProject,
  onOpenCreateProject,
  onOpenNotifications,
  onOpenSettings,
  onQuickAsk,
  onEmergencyStop,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      window.setTimeout(() => inputRef.current?.focus(), 0);
    }
  }, [open]);

  if (!open) return null;

  const q = query.trim().toLowerCase();
  const matchingRoutes = QUICK_ROUTES.filter((r) =>
    r.label.toLowerCase().includes(q),
  );
  const showNotificationsAction = "open notifications & approvals".includes(q);
  const matchingAgents = agents.filter((a) =>
    a.name.toLowerCase().includes(q),
  );
  const matchingProjects = projects.filter((p) =>
    p.name.toLowerCase().includes(q),
  );
  const showNewProject = !q || "new project".includes(q) || "create project".includes(q);

  return (
    <Modal variant="settings" onClick={onClose}>
      <div
        className="w-full max-w-lg rounded-xl border border-border-strong bg-surface p-3 shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-2 border-b border-border-subtle pb-2.5">
          <Search className="h-4 w-4 text-muted" strokeWidth={1.75} />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Escape") onClose();
              if (e.key === "Enter" && query.trim()) {
                onQuickAsk(query.trim());
                onClose();
              }
            }}
            placeholder="Ask NEXUS, jump to view, or select @agent…"
            className="min-w-0 flex-1 bg-transparent text-sm text-primary placeholder:text-muted focus:outline-none"
          />
          <kbd className="rounded border border-border-subtle bg-canvas px-1.5 py-0.5 font-mono text-[10px] text-muted">
            ESC
          </kbd>
        </div>

        <div className="mt-2 max-h-72 space-y-1 overflow-y-auto text-xs">
          {query.trim() && (
            <button
              type="button"
              onClick={() => {
                onQuickAsk(query.trim());
                onClose();
              }}
              className="flex w-full items-center gap-2 rounded-lg bg-mint-bg/40 px-3 py-2 text-left text-mint hover:bg-mint-bg"
            >
              <Sparkles className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Ask in Chat: “{query.trim()}”</span>
            </button>
          )}

          {pendingApprovals > 0 && (
            <button
              type="button"
              onClick={() => {
                onOpenNotifications();
                onClose();
              }}
              className="flex w-full items-center justify-between rounded-lg bg-amber-bg/40 px-3 py-2 text-left text-amber hover:bg-amber-bg"
            >
              <span className="inline-flex items-center gap-2">
                <ShieldAlert className="h-3.5 w-3.5" strokeWidth={1.75} />
                Review Pending Autonomous Approvals
              </span>
              <span className="font-mono tabular-nums">{pendingApprovals}</span>
            </button>
          )}

          {showNotificationsAction && (
            <button
              type="button"
              onClick={() => {
                onOpenNotifications();
                onClose();
              }}
              className="flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-primary hover:bg-surface-elevated"
            >
              <span>Open Notifications &amp; Approvals</span>
            </button>
          )}

          {matchingRoutes.map((route) => (
            <button
              key={route.id}
              type="button"
              onClick={() => {
                onNavigate(route.id);
                onClose();
              }}
              className="flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-primary hover:bg-surface-elevated"
            >
              <span>{route.label}</span>
            </button>
          ))}

          {showNewProject && (
            <button
              type="button"
              onClick={() => {
                onOpenCreateProject();
                onClose();
              }}
              className="flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left text-secondary hover:bg-surface-elevated hover:text-primary"
            >
              <Plus className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
              <span>New project</span>
            </button>
          )}

          {matchingProjects.slice(0, 5).map((project) => (
            <button
              key={project.id}
              type="button"
              onClick={() => {
                onSelectProject(project.id);
                onClose();
              }}
              className="flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-secondary hover:bg-surface-elevated hover:text-primary"
            >
              <span className="inline-flex min-w-0 items-center gap-2">
                <Folder className="h-3.5 w-3.5 shrink-0 text-muted" strokeWidth={1.75} />
                <span className="truncate">{project.name}</span>
              </span>
              <span className="text-[11px] text-muted">Project</span>
            </button>
          ))}

          {matchingAgents.slice(0, 4).map((agent) => (
            <button
              key={agent.name}
              type="button"
              onClick={() => {
                onQuickAsk("", agent.name);
                onClose();
              }}
              className="flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-secondary hover:bg-surface-elevated hover:text-primary"
            >
              <span className="font-mono text-mint">@{agent.name}</span>
              <span className="text-[11px] text-muted">{agent.archetype}</span>
            </button>
          ))}

          <div className="border-t border-border-subtle pt-1">
            <button
              type="button"
              onClick={() => {
                onOpenSettings("privacy");
                onClose();
              }}
              className="flex w-full items-center justify-between rounded-lg px-3 py-2 text-left text-secondary hover:bg-surface-elevated hover:text-primary"
            >
              <span>Settings / Privacy &amp; Permissions</span>
            </button>
            <button
              type="button"
              onClick={() => {
                onEmergencyStop();
                onClose();
              }}
              className="flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left text-danger hover:bg-danger-bg"
            >
              <OctagonX className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Emergency Stop All Executions</span>
            </button>
          </div>
        </div>
      </div>
    </Modal>
  );
}
