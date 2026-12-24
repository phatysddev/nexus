import { ArrowUp, Sparkles } from "lucide-react";
import { Keycap } from "../../../components/ui";
import { greetingForHour } from "../../../lib/format";
import { type OverviewModel } from "../hooks/useOverview";

export function QuickAskBar({ model }: { model: OverviewModel }) {
  const {
    greetingHour,
    displayName,
    formattedDate,
    quickPrompt,
    setQuickPrompt,
    quickInputRef,
    onQuickAskSend,
    onOpenCommandPalette,
  } = model;

  const hasText = quickPrompt.trim().length > 0;

  function submit() {
    const trimmed = quickPrompt.trim();
    if (!trimmed) return;
    setQuickPrompt("");
    onQuickAskSend(trimmed);
  }

  return (
    <div className="space-y-4">
      <div className="space-y-1">
        <p className="text-[12.5px] text-muted">{formattedDate}</p>
        <h1 className="text-[24px] font-semibold tracking-tight text-primary">
          {greetingForHour(greetingHour)}, {displayName}
        </h1>
      </div>

      <form
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
        className="flex h-12 w-full items-center gap-3 rounded-2xl border border-border-subtle bg-surface px-4 transition-colors focus-within:border-mint/50 composer-surface"
      >
        <Sparkles className="size-4 shrink-0 text-mint" strokeWidth={1.75} />
        <input
          ref={quickInputRef}
          type="text"
          value={quickPrompt}
          onChange={(e) => setQuickPrompt(e.target.value)}
          placeholder="Ask NEXUS anything…"
          aria-label="Ask NEXUS anything"
          className="min-w-0 flex-1 bg-transparent text-[14px] text-primary outline-none placeholder:text-muted"
        />
        <button
          type="button"
          onClick={onOpenCommandPalette}
          aria-label="Open command palette"
          className="shrink-0 rounded-md transition-opacity hover:opacity-80"
        >
          <Keycap>⌘K</Keycap>
        </button>
        {hasText && (
          <button
            type="submit"
            aria-label="Send to Chat"
            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-mint text-mint-text transition-opacity hover:opacity-90"
          >
            <ArrowUp className="size-4" strokeWidth={2} />
          </button>
        )}
      </form>
    </div>
  );
}
