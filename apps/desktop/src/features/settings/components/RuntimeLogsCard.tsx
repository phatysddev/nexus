import { Copy, RefreshCw, Search, Terminal } from "lucide-react";
import { Button, Card } from "../../../components/ui";
import type { RuntimeLogEntry } from "../../../types";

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
  return (
    <Card variant="form">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Terminal className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <h2 className="text-sm font-medium text-primary">
            Runtime Logs (Redacted)
          </h2>
        </div>

        <div className="flex items-center gap-2">
          <Button variant="compact" onClick={onRefresh}>
            <RefreshCw className="h-3 w-3" strokeWidth={1.75} />
            <span>Refresh</span>
          </Button>
          <Button variant="compact" onClick={onCopyLogs}>
            <Copy className="h-3 w-3" strokeWidth={1.75} />
            <span>{copiedLogs ? "Copied" : "Copy"}</span>
          </Button>
        </div>
      </div>

      <div className="relative">
        <Search
          className="pointer-events-none absolute top-1/2 left-3 h-3.5 w-3.5 -translate-y-1/2 text-muted"
          strokeWidth={1.75}
        />
        <input
          type="text"
          value={filter}
          onChange={(e) => onFilterChange(e.target.value)}
          placeholder="Filter runtime logs…"
          className="w-full rounded-lg border border-border-subtle bg-canvas py-1.5 pr-3 pl-8 text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
        />
      </div>

      <pre className="max-h-52 overflow-y-auto whitespace-pre-wrap rounded-xl border border-border-subtle bg-canvas p-3 font-mono text-[11px] leading-relaxed text-secondary">
        {logs.length === 0
          ? "No runtime logs matching current filter."
          : logs
              .map((l) => `[${l.level}] ${l.target} — ${l.message}`)
              .join("\n")}
      </pre>
    </Card>
  );
}
