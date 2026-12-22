import { NexusLogo } from "../components/ui";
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
  onNavigate: (route: RouteId) => void;
  onOpenSettings: (section?: SettingsSection) => void;
  version?: string | null;
  pendingApprovals?: number;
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
  onNavigate,
  onOpenSettings,
  version,
  pendingApprovals = 0,
  runtimeOnline = true,
  showRuntimeWarningDot = false,
  localOnlyActive = false,
  sidebarOpen = true,
  displayName,
  workspaceName,
  avatarUrl,
}: SidebarProps) {
  const displayVersion = version ? `v${version}` : "v0.5.0";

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
                badge={item.id === "approvals" ? pendingApprovals : undefined}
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
