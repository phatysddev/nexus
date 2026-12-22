import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, Search, SquarePen, Trash2, X } from "lucide-react";
import { redactSecrets } from "../../../lib/redact";
import type { ChatThreadSummary } from "../../../types";
import { formatCompactRelativeTime, groupThreadsByRecency } from "../chatPersistence";
import type { ChatModel } from "../hooks/useChat";

export function ChatHistoryPopoverView({
  model,
  onBack,
  onClose,
}: {
  model: ChatModel;
  onBack: () => void;
  onClose: () => void;
}) {
  const {
    threads,
    threadsLoading,
    refreshThreads,
    conversationId,
    temporaryChat,
    sending,
    handleNewChat,
    handleSwitchThread,
    handleDeleteThread,
  } = model;

  const [query, setQuery] = useState("");
  const [filteredThreads, setFilteredThreads] = useState<ChatThreadSummary[] | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const requestSeqRef = useRef(0);

  useEffect(() => {
    searchInputRef.current?.focus();
  }, []);

  useEffect(() => {
    const trimmed = query.trim();
    if (!trimmed) {
      setFilteredThreads(null);
      return;
    }
    const seq = ++requestSeqRef.current;
    const timer = window.setTimeout(() => {
      void refreshThreads(trimmed).then((results) => {
        if (seq === requestSeqRef.current) setFilteredThreads(results);
      });
    }, 120);
    return () => window.clearTimeout(timer);
  }, [query, refreshThreads]);

  const visibleThreads = useMemo(() => {
    const trimmed = query.trim().toLowerCase();
    if (!trimmed) return threads;
    if (filteredThreads !== null) return filteredThreads;
    return threads.filter((t) => t.title.toLowerCase().includes(trimmed));
  }, [filteredThreads, query, threads]);

  const groups = useMemo(() => groupThreadsByRecency(visibleThreads), [visibleThreads]);

  return (
    <div className="flex min-h-0 flex-col">
      {/* Header row */}
      <div className="flex items-center justify-between gap-2 border-b border-border-subtle px-2 py-2">
        <button
          type="button"
          onClick={onBack}
          className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-xs font-medium text-secondary transition-colors hover:bg-surface-elevated hover:text-primary"
        >
          <ArrowLeft className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>History</span>
        </button>

        <button
          type="button"
          disabled={sending}
          aria-label="New conversation"
          title="New conversation"
          onClick={() => {
            handleNewChat();
            onClose();
          }}
          className="inline-flex h-7 w-7 items-center justify-center rounded-lg text-secondary transition-colors hover:bg-surface-elevated hover:text-mint disabled:opacity-50"
        >
          <SquarePen className="h-3.5 w-3.5" strokeWidth={1.75} />
        </button>
      </div>

      {/* Search bar */}
      <div className="border-b border-border-subtle p-2.5">
        <div className="relative flex items-center">
          <Search
            className="pointer-events-none absolute left-2.5 h-3.5 w-3.5 text-muted"
            strokeWidth={1.75}
          />
          <input
            ref={searchInputRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setConfirmDeleteId(null);
            }}
            placeholder="Search conversations..."
            aria-label="Search conversations"
            className="h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed pl-8 pr-7 text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
          />
          {query && (
            <button
              type="button"
              aria-label="Clear search"
              onClick={() => {
                setQuery("");
                searchInputRef.current?.focus();
              }}
              className="absolute right-1.5 flex h-5 w-5 items-center justify-center rounded text-muted transition-colors hover:text-primary"
            >
              <X className="h-3 w-3" strokeWidth={1.75} />
            </button>
          )}
        </div>
      </div>

      {/* Grouped thread list */}
      <div className="max-h-[340px] space-y-3 overflow-y-auto p-2">
        {groups.length === 0 ? (
          <div className="px-3 py-8 text-center text-xs text-muted">
            {threadsLoading
              ? "Loading conversations…"
              : query.trim()
                ? "No matching conversations"
                : "No saved conversations yet"}
          </div>
        ) : (
          groups.map((group) => (
            <div key={group.label} className="space-y-0.5">
              <div className="px-2 pb-1 text-[10px] font-semibold uppercase tracking-[0.08em] text-muted">
                {group.label}
              </div>
              {group.threads.map((thread) => {
                const isActive = !temporaryChat && thread.id === conversationId;
                const isConfirming = confirmDeleteId === thread.id;
                const relTime = formatCompactRelativeTime(thread.lastActivityAt);
                const msgLabel = `${thread.messageCount} ${thread.messageCount === 1 ? "msg" : "msgs"}`;
                const cleanTitle = redactSecrets(thread.title);

                return (
                  <div
                    key={thread.id}
                    className={`group relative flex items-center gap-1 rounded-lg transition-colors ${
                      isActive ? "bg-mint-bg" : "hover:bg-surface-elevated"
                    }`}
                  >
                    {isActive && (
                      <span
                        aria-hidden="true"
                        className="absolute bottom-1.5 left-0 top-1.5 w-[2px] rounded-full bg-mint"
                      />
                    )}
                    <button
                      type="button"
                      disabled={sending}
                      aria-current={isActive ? "true" : undefined}
                      onClick={() => {
                        setConfirmDeleteId(null);
                        void handleSwitchThread(thread.id);
                        onClose();
                      }}
                      className="min-w-0 flex-1 px-2.5 py-2 text-left disabled:opacity-50"
                    >
                      <div className="flex items-center gap-1.5">
                        {isActive && (
                          <span
                            aria-hidden="true"
                            className="h-1.5 w-1.5 shrink-0 rounded-full bg-mint"
                          />
                        )}
                        <span
                          className={`truncate text-xs font-medium ${
                            isActive ? "text-primary" : "text-secondary group-hover:text-primary"
                          }`}
                          title={cleanTitle}
                        >
                          {cleanTitle}
                        </span>
                      </div>
                      <div className="mt-0.5 truncate font-mono text-[10.5px] tabular-nums text-muted">
                        {relTime ? `${relTime} · ${msgLabel}` : msgLabel}
                      </div>
                    </button>

                    {isConfirming ? (
                      <button
                        type="button"
                        onClick={() => {
                          setConfirmDeleteId(null);
                          void handleDeleteThread(thread.id);
                          if (filteredThreads !== null) {
                            setFilteredThreads((prev) =>
                              prev ? prev.filter((item) => item.id !== thread.id) : null,
                            );
                          }
                        }}
                        onBlur={() => setConfirmDeleteId(null)}
                        className="mr-1.5 shrink-0 rounded-md bg-danger-bg px-2 py-1 text-[10.5px] font-medium text-danger transition-colors hover:brightness-110"
                      >
                        Delete?
                      </button>
                    ) : (
                      <button
                        type="button"
                        aria-label={`Delete ${cleanTitle}`}
                        title="Delete conversation"
                        onClick={() => setConfirmDeleteId(thread.id)}
                        className="mr-1.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-muted opacity-0 transition-opacity hover:bg-danger-bg hover:text-danger focus-visible:opacity-100 group-hover:opacity-100 group-focus-within:opacity-100"
                      >
                        <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
