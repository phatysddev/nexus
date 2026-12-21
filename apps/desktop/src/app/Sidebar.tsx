import { ChevronRight, Settings } from "lucide-react";
import { StatusPill } from "../components/ui";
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
}: SidebarProps) {
  const displayVersion = version ? `v${version}` : "v0.5.0";

  return (
    <aside className="flex w-[220px] shrink-0 select-none flex-col border-r border-border-subtle bg-sidebar">
      {/* Header */}
      <div className="space-y-3 border-b border-border-subtle px-4 py-4">
        <div className="flex items-center gap-2.5">
          <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-mint/25 bg-surface-recessed highlight-top">
            <span className="flex h-5 w-5 items-center justify-center rounded-full border border-mint/45 bg-mint-bg">
              <span className="h-2 w-2 rounded-full bg-mint shadow-[0_0_8px_var(--accent-mint-glow)]" />
            </span>
          </div>
          <div className="min-w-0">
            <div className="text-sm font-semibold tracking-tight text-primary">
              NEXUS
            </div>
            <div className="font-mono text-[11px] text-muted">
              {displayVersion} · Local
            </div>
          </div>
        </div>

        <StatusPill
          tone="mint"
          dot
          label="Local runtime · Online"
          className="w-full justify-start"
        />
      </div>

      {/* Primary Navigation */}
      <div className="flex-1 space-y-5 overflow-y-auto px-3 py-4">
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
      <div className="mt-auto space-y-2 border-t border-border-subtle p-3">
        <button
          type="button"
          onClick={() => onOpenSettings()}
          className={`group relative flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-[13px] transition-colors ${
            activeRoute === "settings"
              ? "highlight-top bg-mint-bg font-medium text-primary before:absolute before:bottom-1.5 before:left-0 before:top-1.5 before:w-[2px] before:rounded-full before:bg-mint"
              : "text-secondary hover:bg-surface-elevated hover:text-primary"
          }`}
        >
          <Settings
            className={`h-4 w-4 shrink-0 ${
              activeRoute === "settings"
                ? "text-mint"
                : "text-muted group-hover:text-secondary"
            }`}
            strokeWidth={1.75}
          />
          <span>Settings</span>
        </button>

        <button
          type="button"
          onClick={() => onOpenSettings("profile")}
          className="flex w-full items-center justify-between gap-2 rounded-lg border border-border-subtle bg-surface px-2.5 py-2 text-left transition-colors hover:border-border-strong hover:bg-surface-elevated"
        >
          <div className="flex min-w-0 items-center gap-2.5">
            <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full border border-mint/40 bg-mint-bg text-[11px] font-semibold text-mint">
              N
            </div>
            <div className="min-w-0">
              <div className="truncate text-xs font-medium text-primary">
                Local User
              </div>
              <div className="truncate text-[11px] text-muted">
                Personal Workspace
              </div>
            </div>
          </div>
          <ChevronRight
            className="h-3.5 w-3.5 shrink-0 text-muted"
            strokeWidth={1.75}
          />
        </button>
      </div>
    </aside>
  );
}
