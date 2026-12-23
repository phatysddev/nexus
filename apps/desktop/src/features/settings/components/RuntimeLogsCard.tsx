import { useState } from "react";
import { ChevronRight, Copy, RefreshCw } from "lucide-react";
import { SearchInput } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import type { RuntimeLogEntry } from "../../../types";
import { SettingsGroup } from "./SettingsPrimitives";

interface RuntimeLogsCardProps {
  logs: RuntimeLogEntry[];
  filter: string;
  onFilterChange: (value: string) => void;
  copiedLogs: boolean;
  onRefresh: () => void;
  onCopyLogs: () => void;
}

export function RuntimeLogsCard({
  logs,
  filter,
  onFilterChange,
  copiedLogs,
  onRefresh,
  onCopyLogs,
}: RuntimeLogsCardProps) {
  const [expanded, setExpanded] = useState(false);

  return (
    <SettingsGroup title="Runtime logs" className="mt-8">
      <div className="flex flex-wrap items-center justify-between gap-3 py-3.5">
        <button
          type="button"
          aria-expanded={expanded}
          onClick={() => setExpanded((open) => !open)}
          className="group flex min-w-0 flex-1 items-center justify-between gap-3 text-left"
        >
          <div className="min-w-0">
            <div className="text-[13.5px] font-medium text-primary">
              Redacted logs
            </div>
            <div className="mt-0.5 truncate font-mono text-xs tabular-nums text-muted">
              {logs.length} {logs.length === 1 ? "entry" : "entries"}
            </div>
          </div>
          <span className="flex shrink-0 items-center gap-1 text-xs text-muted transition-colors group-hover:text-secondary">
            <span>{expanded ? "Hide" : "View"}</span>
            <ChevronRight
              className={`h-3.5 w-3.5 transition-transform ${expanded ? "rotate-90" : ""}`}
              strokeWidth={1.75}
            />
          </span>
        </button>

        <div className="flex shrink-0 items-center gap-1 text-xs">
          <button
            type="button"
            onClick={onRefresh}
            aria-label="Refresh runtime logs"
            className="rounded-md p-1.5 text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary"
          >
            <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
          </button>
          <button
            type="button"
            onClick={onCopyLogs}
            className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary"
          >
            <Copy className="h-3 w-3" strokeWidth={1.75} />
            <span>{copiedLogs ? "Copied" : "Copy"}</span>
          </button>
        </div>
      </div>

      {expanded && (
        <div className="space-y-3 pb-4">
          <SearchInput
            label="Filter runtime logs"
            value={filter}
            onChange={onFilterChange}
            focusOnSlash={false}
            blurOnEscape
            widthClassName="w-full"
          />
          <pre className="max-h-56 overflow-y-auto whitespace-pre-wrap rounded-lg border border-border-subtle bg-surface-recessed p-3 font-mono text-[11px] leading-relaxed text-secondary">
            {logs.length === 0
              ? "No runtime logs matching current filter."
              : logs
                  .map(
                    (l) =>
                      `[${l.level}] ${l.target} — ${collapseEmbeddedHomePaths(l.message)}`,
                  )
                  .join("\n")}
          </pre>
        </div>
      )}
    </SettingsGroup>
  );
}
