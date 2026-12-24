import { ArrowLeft, ArrowUpRight, Search, X } from "lucide-react";
import { useMemo, useRef } from "react";
import { SETTINGS_GROUPS, type SettingsSection } from "../../../app/routes";

interface SettingsSidebarProps {
  displayName: string;
  activeSection: SettingsSection;
  searchQuery: string;
  onSearchChange: (query: string) => void;
  onSelectSection: (section: SettingsSection) => void;
  onBackToApp: () => void;
}

export function SettingsSidebar({
  displayName,
  activeSection,
  searchQuery,
  onSearchChange,
  onSelectSection,
  onBackToApp,
}: SettingsSidebarProps) {
  const inputRef = useRef<HTMLInputElement>(null);

  const filteredGroups = useMemo(() => {
    const query = searchQuery.trim().toLowerCase();
    if (!query) return SETTINGS_GROUPS;

    return SETTINGS_GROUPS.map((group) => {
      const groupMatch = group.label.toLowerCase().includes(query);
      const items = group.items.filter((item) => {
        if (groupMatch) return true;
        if (item.label.toLowerCase().includes(query)) return true;
        if (item.description.toLowerCase().includes(query)) return true;
        return item.keywords?.some((kw) => kw.toLowerCase().includes(query)) ?? false;
      });
      return { ...group, items };
    }).filter((group) => group.items.length > 0);
  }, [searchQuery]);

  return (
    <aside className="flex w-[236px] shrink-0 select-none flex-col border-r border-border-subtle bg-sidebar">
      {/* Safe macOS traffic-light & titlebar drag region */}
      <div data-tauri-drag-region className="h-8 shrink-0" />

      <div className="space-y-3 px-3 pb-3">
        <button
          type="button"
          onClick={onBackToApp}
          className="flex h-8 w-full items-center gap-2 rounded-lg px-2.5 text-[13px] text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
        >
          <ArrowLeft className="h-3.5 w-3.5 shrink-0" strokeWidth={1.75} />
          <span>Back to app</span>
        </button>

        <div className="flex h-8 items-center gap-2 rounded-full border border-border-subtle bg-surface-recessed px-2.5 transition-colors focus-within:border-border-strong">
          <Search className="h-3.5 w-3.5 shrink-0 text-muted" strokeWidth={1.75} />
          <input
            ref={inputRef}
            type="text"
            value={searchQuery}
            onChange={(event) => onSearchChange(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Escape") {
                if (searchQuery) {
                  event.preventDefault();
                  event.stopPropagation();
                  onSearchChange("");
                } else {
                  inputRef.current?.blur();
                }
              }
            }}
            placeholder="Search settings..."
            aria-label="Search settings"
            className="min-w-0 flex-1 bg-transparent text-[12.5px] text-primary placeholder:text-muted outline-none"
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => {
                onSearchChange("");
                inputRef.current?.focus();
              }}
              aria-label="Clear search"
              className="rounded-full p-0.5 text-muted transition-colors hover:text-primary"
            >
              <X className="h-3 w-3" strokeWidth={1.75} />
            </button>
          )}
        </div>

        <button
          type="button"
          onClick={() => onSelectSection("profile")}
          className={`flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left transition-colors ${
            activeSection === "profile"
              ? "bg-surface-elevated text-primary"
              : "hover:bg-surface-elevated/60"
          }`}
        >
          <span className="flex min-w-0 items-center gap-2.5">
            <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-border-subtle bg-surface-elevated text-[11px] font-medium text-primary">
              {Array.from(displayName)[0]?.toUpperCase()}
            </span>
            <span className="truncate text-[13px] font-medium text-primary">
              {displayName}
            </span>
          </span>
          <ArrowUpRight className="h-3.5 w-3.5 shrink-0 text-muted" strokeWidth={1.75} />
        </button>
      </div>

      <div className="flex-1 overflow-y-auto px-3 pb-5 pt-1">
        {filteredGroups.length === 0 ? (
          <div className="px-2.5 py-4 text-xs text-muted">
            No matching settings
          </div>
        ) : (
          <div className="space-y-4">
            {filteredGroups.map((group) => (
              <div key={group.label}>
                <div className="mb-1 px-2.5 text-[11px] font-medium text-muted">
                  {group.label}
                </div>
                <nav className="space-y-0.5" aria-label={group.label}>
                  {group.items.map((item) => {
                    const Icon = item.icon;
                    const active = item.id === activeSection;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        onClick={() => onSelectSection(item.id)}
                        aria-current={active ? "page" : undefined}
                        className={`flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-[13px] transition-colors ${
                          active
                            ? "bg-surface-elevated font-medium text-primary"
                            : "text-secondary hover:bg-surface-elevated/60 hover:text-primary"
                        }`}
                      >
                        <Icon
                          className={`h-4 w-4 shrink-0 ${
                            active ? "text-primary" : "text-muted"
                          }`}
                          strokeWidth={1.75}
                        />
                        <span className="truncate">{item.label}</span>
                      </button>
                    );
                  })}
                </nav>
              </div>
            ))}
          </div>
        )}
      </div>
    </aside>
  );
}
