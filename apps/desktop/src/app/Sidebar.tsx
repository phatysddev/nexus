import { Folder, FolderGit2, Plus } from "lucide-react";
import { NexusLogo } from "../components/ui";
import { APP_VERSION } from "../lib/version";
import type { Project } from "../types";
import { AccountMenu } from "./AccountMenu";
import {
  LIBRARY_NAV,
  type NavItem,
  type RouteId,
  type SettingsSection,
  WORKSPACE_NAV,
} from "./routes";

interface SidebarProps {
  activeRoute: RouteId;
  projects: Project[];
  activeProjectId: string | null;
  onNavigate: (route: RouteId) => void;
  onSelectProject: (projectId: string) => void;
  onOpenCreateProject: () => void;
  onOpenSettings: (section?: SettingsSection) => void;
  version?: string | null;
  runtimeOnline?: boolean;
  showRuntimeWarningDot?: boolean;
  localOnlyActive?: boolean;
  sidebarOpen?: boolean;
  displayName?: string;
  workspaceName?: string;
  avatarUrl?: string | null;
}

function SidebarNavRow({
  item,
  active,
  badge,
  onClick,
}: {
  item: NavItem;
  active: boolean;
  badge?: number;
  onClick: () => void;
}) {
  const Icon = item.icon;

  return (
    <button
      type="button"
      onClick={onClick}
      className={`group relative flex w-full items-center justify-between rounded-lg px-2.5 py-2 text-[13px] transition-colors ${
        active
          ? "highlight-top bg-mint-bg font-medium text-primary before:absolute before:bottom-1.5 before:left-0 before:top-1.5 before:w-[2px] before:rounded-full before:bg-mint"
          : "text-secondary hover:bg-surface-elevated hover:text-primary"
      }`}
    >
      <span className="flex min-w-0 items-center gap-2.5">
        <Icon
          className={`h-4 w-4 shrink-0 ${
            active ? "text-mint" : "text-muted group-hover:text-secondary"
          }`}
          strokeWidth={1.75}
        />
        <span className="truncate">{item.label}</span>
      </span>

      {badge !== undefined && badge > 0 && (
        <span className="ml-2 inline-flex min-w-[18px] items-center justify-center rounded-full bg-amber-bg px-1.5 py-0.5 text-[11px] font-medium leading-none text-amber tabular-nums">
          {badge}
        </span>
      )}
    </button>
  );
}

export function Sidebar({
  activeRoute,
  projects,
  activeProjectId,
  onNavigate,
  onSelectProject,
  onOpenCreateProject,
  onOpenSettings,
  version,
  runtimeOnline = true,
  showRuntimeWarningDot = false,
  localOnlyActive = false,
  sidebarOpen = true,
  displayName,
  workspaceName,
  avatarUrl,
}: SidebarProps) {
  const displayVersion = version ? `v${version}` : `v${APP_VERSION}`;

  return (
    <aside className="flex w-[220px] shrink-0 select-none flex-col border-r border-border-subtle bg-sidebar">
      {/* Header */}
      <div data-tauri-drag-region className="px-4 pb-2 pt-4">
        <div className="flex items-center gap-2.5">
          <NexusLogo size={32} variant="badge" />
          <div className="min-w-0">
            <div className="text-sm font-semibold tracking-tight text-primary">
              NEXUS
            </div>
            <div className="font-mono text-[11px] text-muted">
              {displayVersion} · Local
            </div>
          </div>
        </div>
      </div>

      {/* Primary Navigation */}
      <div className="flex-1 space-y-5 overflow-y-auto px-3 pb-3 pt-3">
        <div>
          <div className="mb-1.5 px-2.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
            WORKSPACE
          </div>
          <nav className="space-y-0.5" aria-label="Workspace navigation">
            {WORKSPACE_NAV.map((item) => (
              <SidebarNavRow
                key={item.id}
                item={item}
                active={activeRoute === item.id}
                onClick={() => onNavigate(item.id)}
              />
            ))}
          </nav>
        </div>

        <div>
          <div className="mb-1.5 px-2.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
            LIBRARY
          </div>
          <nav className="space-y-0.5" aria-label="Library navigation">
            {LIBRARY_NAV.map((item) => (
              <SidebarNavRow
                key={item.id}
                item={item}
                active={activeRoute === item.id}
                onClick={() => onNavigate(item.id)}
              />
            ))}
          </nav>
        </div>

        <div className="group">
          <div className="mb-1.5 flex items-center justify-between px-2.5">
            <span className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              PROJECTS
            </span>
            <button
              type="button"
              onClick={onOpenCreateProject}
              aria-label="New project"
              title="New project"
              className={`flex h-5 w-5 items-center justify-center rounded-md text-muted transition-opacity hover:bg-[var(--bg-surface)] hover:text-primary focus-visible:opacity-100 ${
                projects.length === 0
                  ? "opacity-60 group-hover:opacity-100 group-focus-within:opacity-100"
                  : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
              }`}
            >
              <Plus className="h-[14px] w-[14px]" strokeWidth={1.75} />
            </button>
          </div>
          <nav className="space-y-0.5" aria-label="Projects navigation">
            {projects.length === 0 ? (
              <button
                type="button"
                onClick={onOpenCreateProject}
                className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-[13px] text-muted transition-colors hover:bg-surface-elevated hover:text-primary"
              >
                <Plus className="h-[14px] w-[14px] shrink-0" strokeWidth={1.75} />
                <span className="truncate">New project</span>
              </button>
            ) : (
              projects.map((project) => {
                const active = activeRoute === "project" && activeProjectId === project.id;
                const Icon = project.gitConnected ? FolderGit2 : Folder;
                return (
                  <button
                    key={project.id}
                    type="button"
                    onClick={() => onSelectProject(project.id)}
                    title={project.name}
                    className={`group/proj relative flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-[13px] transition-colors ${
                      active
                        ? "highlight-top bg-mint-bg font-medium text-primary before:absolute before:bottom-1.5 before:left-0 before:top-1.5 before:w-[2px] before:rounded-full before:bg-mint"
                        : "text-secondary hover:bg-surface-elevated hover:text-primary"
                    }`}
                  >
                    <Icon
                      className={`h-[14px] w-[14px] shrink-0 ${
                        active ? "text-mint" : "text-muted group-hover/proj:text-secondary"
                      }`}
                      strokeWidth={1.75}
                    />
                    <span className="truncate">{project.name}</span>
                  </button>
                );
              })
            )}
          </nav>
        </div>
      </div>

      {/* Pinned Footer */}
      <div className="mt-auto px-2.5 pb-2.5 pt-1">
        <AccountMenu
          displayName={displayName}
          workspaceName={workspaceName}
          avatarUrl={avatarUrl}
          runtimeOnline={runtimeOnline}
          showRuntimeWarningDot={showRuntimeWarningDot}
          localOnlyActive={localOnlyActive}
          sidebarOpen={sidebarOpen}
          onOpenSettings={onOpenSettings}
        />
      </div>
    </aside>
  );
}
