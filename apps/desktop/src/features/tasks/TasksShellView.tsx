import {
  CheckSquare
} from "lucide-react";
import {
  StatusPill
} from "../../components/ui";

const KANBAN_COLUMNS = [
  "To Do",
  "In Progress",
  "Blocked",
  "In Review",
  "Done",
] as const;

export function TasksShellView() {
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden px-6 py-6">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h1 className="text-2xl font-semibold tracking-tight text-primary">
            Tasks
          </h1>
          <p className="mt-1 text-[13px] text-secondary">
            Goal decomposition and multi-agent execution tracking.
          </p>
        </div>
        <StatusPill tone="neutral" label="0 active tasks" />
      </div>

      <div className="mt-6 grid min-h-0 flex-1 grid-cols-1 gap-3 overflow-x-auto md:grid-cols-5">
        {KANBAN_COLUMNS.map((col) => (
          <div
            key={col}
            className="flex min-w-[200px] flex-col rounded-xl border border-border-subtle bg-surface p-3.5"
          >
            <div className="flex items-center justify-between border-b border-border-subtle pb-2.5">
              <span className="flex items-center gap-2 text-xs font-medium text-primary">
                <CheckSquare className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
                {col}
              </span>
              <span className="font-mono text-[11px] text-muted">0</span>
            </div>
            <div className="flex flex-1 items-center justify-center py-8 text-center text-xs text-muted">
              Empty
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
