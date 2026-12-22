import { ChevronRight } from "lucide-react";
import { useState } from "react";
import type { SettingsModel } from "../hooks/useSettings";
import { AdvancedModelControls } from "./AdvancedModelControls";
import { AutoRoutingCard } from "./AutoRoutingCard";

export function AdvancedRoutingSection({ model }: { model: SettingsModel }) {
  const [expanded, setExpanded] = useState(false);

  return (
    <div>
      <button
        type="button"
        onClick={() => setExpanded((value) => !value)}
        aria-expanded={expanded}
        className="group flex w-full items-center justify-between gap-4 py-3.5 text-left"
      >
        <div className="min-w-0">
          <div className="text-[13.5px] font-medium text-primary">
            Advanced routing
          </div>
          <div className="mt-0.5 truncate text-xs text-muted">
            Fallback, triage, and auto-router decision settings
          </div>
        </div>
        <span className="flex shrink-0 items-center gap-1 text-xs text-muted transition-colors group-hover:text-secondary">
          <span>Configure</span>
          <ChevronRight
            className={`h-3.5 w-3.5 transition-transform ${expanded ? "rotate-90" : ""}`}
            strokeWidth={1.75}
          />
        </span>
      </button>

      {expanded && (
        <div className="border-t border-border-subtle/60 pb-4 pl-4">
          <AdvancedModelControls model={model} />
          <div className="border-t border-border-subtle">
            <AutoRoutingCard model={model} />
          </div>
        </div>
      )}
    </div>
  );
}
