import { EyeOff } from "lucide-react";
import { Fragment } from "react";
import { StatusPill, ToggleSwitch } from "../components/ui";
import {
  getBreadcrumb,
  type RouteId,
  type SettingsSection,
} from "./routes";

interface TopBarProps {
  route: RouteId;
  settingsSection: SettingsSection;
  subBreadcrumb?: string | null;
  temporaryChat: boolean;
  localOnlyActive: boolean;
  onToggleTemporaryChat: (next: boolean) => void;
}

function formatOverviewDate(): string {
  return new Intl.DateTimeFormat("en-US", {
    weekday: "long",
    month: "short",
    day: "numeric",
  }).format(new Date());
}

export function TopBar({
  route,
  settingsSection,
  subBreadcrumb,
  temporaryChat,
  localOnlyActive,
  onToggleTemporaryChat,
}: TopBarProps) {
  const baseSegments = getBreadcrumb(route, settingsSection);
  const segments =
    subBreadcrumb && route === "agents"
      ? [...baseSegments, subBreadcrumb]
      : baseSegments;

  return (
    <header className="flex h-[48px] shrink-0 items-center justify-between gap-4 border-b border-border-subtle bg-canvas px-6">
      {/* Left: Date / Thread Title / Breadcrumb */}
      <div className="flex min-w-0 items-center gap-2 text-[13px]">
        {route === "overview" ? (
          <div className="flex items-center gap-2.5 truncate">
            <span className="font-medium text-primary">
              {formatOverviewDate()}
            </span>
            <span className="text-muted">/</span>
            <span className="text-secondary">Overview</span>
          </div>
        ) : route === "chat" ? (
          <div className="flex items-center gap-2 truncate">
            <span className="text-muted">Workspace</span>
            <span className="text-muted">/</span>
            <span className="text-secondary">Chat</span>
            <span className="text-muted">/</span>
            <span className="truncate font-medium text-primary">
              New Conversation
            </span>
          </div>
        ) : (
          <nav aria-label="Breadcrumb" className="flex items-center gap-2 truncate">
            {segments.map((segment, index) => {
              const isLast = index === segments.length - 1;
              return (
                <Fragment key={`${segment}-${index}`}>
                  {index > 0 && <span className="text-muted">/</span>}
                  <span
                    className={
                      isLast
                        ? "truncate font-medium text-primary"
                        : "text-muted"
                    }
                  >
                    {segment}
                  </span>
                </Fragment>
              );
            })}
          </nav>
        )}
      </div>

      {/* Right: Chat Temporary Toggle + Persistent Runtime Pills */}
      <div className="flex shrink-0 items-center gap-2.5">
        {route === "chat" && (
          <div className="flex items-center gap-2 rounded-full border border-border-subtle bg-surface px-2.5 py-1">
            <EyeOff className="h-3.5 w-3.5 text-secondary" strokeWidth={1.75} />
            <span className="text-[11px] font-medium text-secondary">
              Temporary Chat
            </span>
            <ToggleSwitch
              checked={temporaryChat}
              onChange={onToggleTemporaryChat}
              label="Toggle Temporary Chat"
              className="[&>span:last-child]:sr-only"
            />
          </div>
        )}

        <StatusPill tone="mint" dot label="Local Runtime: Running" />
        <StatusPill
          tone={localOnlyActive ? "mint" : "neutral"}
          dot={localOnlyActive}
          label={localOnlyActive ? "Local-only" : "Cloud + Local"}
        />
      </div>
    </header>
  );
}
