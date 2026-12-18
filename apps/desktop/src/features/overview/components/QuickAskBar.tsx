import { RefreshCw, Sparkles } from "lucide-react";
import { greetingForHour } from "../../../lib/format";
import { type OverviewModel } from "../hooks/useOverview";

export function QuickAskBar({ model }: { model: OverviewModel }) {
  const {
    onOpenChat, quickPrompt, setQuickPrompt, quickInputRef,
    loading, refresh, now, formattedDate,
  } = model;
  return (
    <div className="flex flex-col gap-4 lg:flex-row lg:items-center lg:justify-between">
      <div>
        <div className="text-xs font-medium text-muted">
          {formattedDate}
        </div>
        <h1 className="mt-0.5 text-2xl font-semibold tracking-tight text-primary">
          {greetingForHour(now.getHours())}, Local User
        </h1>
      </div>

      <div className="flex w-full max-w-lg items-center gap-2">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            onOpenChat(quickPrompt.trim() || undefined);
          }}
          className="flex flex-1 items-center gap-2.5 rounded-xl border border-border-subtle bg-surface px-3.5 py-2 focus-within:border-border-strong"
        >
          <Sparkles
            className="h-4 w-4 shrink-0 text-mint"
            strokeWidth={1.75}
          />
          <input
            ref={quickInputRef}
            type="text"
            value={quickPrompt}
            onChange={(e) => setQuickPrompt(e.target.value)}
            placeholder="Quick Ask NEXUS…"
            className="min-w-0 flex-1 bg-transparent text-[13px] text-primary placeholder:text-muted focus:outline-none"
          />
          <kbd className="rounded-md border border-border-subtle bg-canvas px-1.5 py-0.5 font-mono text-[11px] text-muted">
            ⌘K
          </kbd>
        </form>

        <button
          type="button"
          onClick={() => void refresh()}
          disabled={loading}
          title="Refresh overview"
          className="inline-flex items-center gap-1.5 rounded-xl border border-border-subtle bg-surface px-3 py-2.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
        >
          <RefreshCw
            className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`}
            strokeWidth={1.75}
          />
        </button>
      </div>
    </div>
  );
}
