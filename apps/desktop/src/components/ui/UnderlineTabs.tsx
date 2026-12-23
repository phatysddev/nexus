import type { KeyboardEvent } from "react";

interface UnderlineTabsProps<Id extends string> {
  label: string;
  tabs: readonly { id: Id; label: string; count?: number | null }[];
  value: Id;
  onChange: (value: Id) => void;
  tabId: (id: Id) => string;
  panelId?: string;
  className?: string;
  underlineClassName?: string;
}

export function UnderlineTabs<Id extends string>({
  label, tabs, value, onChange, tabId, panelId,
  className = "gap-4 sm:gap-6",
  underlineClassName = "after:-bottom-[calc(0.625rem+1px)]",
}: UnderlineTabsProps<Id>) {
  function navigate(event: KeyboardEvent<HTMLButtonElement>, index: number) {
    const last = tabs.length - 1;
    const next = {
      ArrowRight: (index + 1) % tabs.length,
      ArrowLeft: (index + last) % tabs.length,
      Home: 0,
      End: last,
    }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    const id = tabs[next].id;
    onChange(id);
    document.getElementById(tabId(id))?.focus();
  }

  return (
    <div role="tablist" aria-label={label} className={`flex min-h-8 shrink-0 items-stretch ${className}`}>
      {tabs.map((tab, index) => {
        const active = tab.id === value;
        return (
          <button
            key={tab.id}
            id={tabId(tab.id)}
            type="button"
            role="tab"
            aria-controls={panelId}
            aria-selected={active}
            tabIndex={active ? 0 : -1}
            onKeyDown={(event) => navigate(event, index)}
            onClick={() => onChange(tab.id)}
            className={`relative inline-flex items-center gap-1.5 whitespace-nowrap rounded-sm text-[13px] font-medium transition-colors ${
              active
                ? `text-primary after:absolute after:inset-x-0 after:h-0.5 after:bg-mint ${underlineClassName}`
                : "text-muted hover:text-primary"
            }`}
          >
            <span>{tab.label}</span>
            {tab.count != null && (
              <span className="font-mono text-[11px] tabular-nums text-muted">{tab.count}</span>
            )}
          </button>
        );
      })}
    </div>
  );
}
