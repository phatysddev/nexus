import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  ArrowUpRight,
  Check,
  ChevronDown,
  KeyRound,
  ListFilter,
  Plug,
  Plus,
  RefreshCw,
} from "lucide-react";
import { SearchInput, StatusDot } from "../../../components/ui";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { type DirectoryTab, type PluginStatusFilter } from "../plugins";

const FILTER_OPTIONS: readonly { id: PluginStatusFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "connected", label: "Connected" },
  { id: "available", label: "Available" },
];

export function PluginsHeader({ model }: { model: PluginsConnectionsModel }) {
  const {
    loading,
    searchQuery,
    setSearchQuery,
    directoryTab,
    setDirectoryTab,
    statusFilter,
    setStatusFilter,
    googleAuth,
    refreshServers,
    openCreateServerModal,
    setOauthMessage,
    setGoogleModalOpen,
    directoryCounts,
    totalCounts,
    normalizedQuery,
  } = model;

  const [addOpen, setAddOpen] = useState(false);
  const [filterOpen, setFilterOpen] = useState(false);
  const addRef = useRef<HTMLDivElement>(null);
  const addTriggerRef = useRef<HTMLButtonElement>(null);
  const filterRef = useRef<HTMLDivElement>(null);
  const filterTriggerRef = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!addOpen && !filterOpen) return;
    function onPointerDown(event: MouseEvent) {
      const target = event.target as Node;
      if (addOpen && addRef.current && !addRef.current.contains(target)) {
        setAddOpen(false);
      }
      if (filterOpen && filterRef.current && !filterRef.current.contains(target)) {
        setFilterOpen(false);
      }
    }
    function onKeyDown(event: globalThis.KeyboardEvent) {
      if (event.key !== "Escape") return;
      if (addOpen) {
        event.preventDefault();
        event.stopPropagation();
        setAddOpen(false);
        addTriggerRef.current?.focus();
      } else if (filterOpen) {
        event.preventDefault();
        event.stopPropagation();
        setFilterOpen(false);
        filterTriggerRef.current?.focus();
      }
    }
    document.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown, true);
    };
  }, [addOpen, filterOpen]);

  const isFiltered = statusFilter !== "all";
  const showMatchCounts = Boolean(normalizedQuery) || isFiltered;

  const tabs: readonly { id: DirectoryTab; label: string; count: number }[] = [
    {
      id: "plugins",
      label: "Plugins",
      count: showMatchCounts ? directoryCounts.plugins : totalCounts.plugins,
    },
    {
      id: "local",
      label: "Local Tools",
      count: showMatchCounts ? directoryCounts.local : totalCounts.local,
    },
  ];

  function handleTabKeyDown(event: KeyboardEvent<HTMLButtonElement>, idx: number) {
    if (event.key !== "ArrowRight" && event.key !== "ArrowLeft") return;
    event.preventDefault();
    const nextIdx =
      event.key === "ArrowRight"
        ? (idx + 1) % tabs.length
        : (idx - 1 + tabs.length) % tabs.length;
    setDirectoryTab(tabs[nextIdx].id);
    document.getElementById(`plugins-dir-tab-${tabs[nextIdx].id}`)?.focus();
  }

  return (
    <header className="mb-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-[22px] font-semibold tracking-tight text-primary">
          Plugins &amp; Connections
        </h1>

        <div className="flex items-center gap-2">
          <SearchInput
            pill
            label="Search plugins or tools"
            value={searchQuery}
            onChange={setSearchQuery}
            widthClassName="w-44 sm:w-56 focus-within:w-64"
            blurOnEscape
          />

          <button
            type="button"
            disabled={loading}
            onClick={() => void refreshServers()}
            aria-label="Refresh connections"
            title="Refresh connections"
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-border-subtle bg-surface-recessed text-muted transition-colors hover:border-border-strong hover:bg-surface-elevated hover:text-primary focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:opacity-45"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${loading ? "animate-spin motion-reduce:animate-none" : ""}`}
              strokeWidth={1.75}
            />
          </button>

          <div ref={addRef} className="relative">
            <button
              ref={addTriggerRef}
              type="button"
              aria-haspopup="menu"
              aria-expanded={addOpen}
              onClick={() => {
                setFilterOpen(false);
                setAddOpen((open) => !open);
              }}
              className="inline-flex h-8 shrink-0 items-center gap-1 rounded-full bg-mint px-3.5 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2"
            >
              <Plus className="h-3.5 w-3.5" strokeWidth={2} />
              <span>Add</span>
              <ChevronDown
                className={`h-3 w-3 opacity-80 transition-transform ${addOpen ? "rotate-180" : ""}`}
                strokeWidth={2}
              />
            </button>

            {addOpen && (
              <div
                role="menu"
                aria-label="Add connection"
                className="popover-surface absolute right-0 z-30 mt-2 min-w-[252px] rounded-xl border border-border-strong p-1.5"
              >
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setAddOpen(false);
                    openCreateServerModal();
                  }}
                  className="flex w-full items-start gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors hover:bg-surface-elevated focus-visible:outline-2 focus-visible:outline-mint focus-visible:-outline-offset-2"
                >
                  <Plug
                    className="mt-0.5 h-4 w-4 shrink-0 text-secondary"
                    strokeWidth={1.75}
                  />
                  <span className="min-w-0">
                    <span className="block text-[13px] font-medium text-primary">
                      Add MCP server (Stdio)
                    </span>
                    <span className="block text-[11.5px] text-muted">
                      Connect a local stdio MCP server
                    </span>
                  </span>
                </button>

                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setAddOpen(false);
                    setOauthMessage(null);
                    setGoogleModalOpen(true);
                  }}
                  className="flex w-full items-start gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors hover:bg-surface-elevated focus-visible:outline-2 focus-visible:outline-mint focus-visible:-outline-offset-2"
                >
                  <KeyRound
                    className="mt-0.5 h-4 w-4 shrink-0 text-secondary"
                    strokeWidth={1.75}
                  />
                  <span className="min-w-0 flex-1">
                    <span className="flex items-center gap-1.5 text-[13px] font-medium text-primary">
                      <span>Manage Google Workspace OAuth</span>
                      {googleAuth.connected && <StatusDot tone="mint" label="Connected" />}
                    </span>
                    <span className="block text-[11.5px] text-muted">
                      Gmail, Calendar, Drive &amp; Sheets
                    </span>
                  </span>
                </button>
              </div>
            )}
          </div>
        </div>
      </div>

      <div className="mt-5 flex flex-wrap items-center justify-between gap-3">
        <div
          role="tablist"
          aria-label="Plugins directory sections"
          className="inline-flex items-center gap-1.5"
        >
          {tabs.map((tab, idx) => {
            const active = directoryTab === tab.id;
            return (
              <button
                key={tab.id}
                id={`plugins-dir-tab-${tab.id}`}
                type="button"
                role="tab"
                aria-selected={active}
                tabIndex={active ? 0 : -1}
                onKeyDown={(e) => handleTabKeyDown(e, idx)}
                onClick={() => setDirectoryTab(tab.id)}
                className={`inline-flex items-center gap-1.5 rounded-full border px-3.5 py-1.5 text-[13px] font-medium transition-colors focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 ${
                  active
                    ? "border-border-strong bg-surface-elevated text-primary"
                    : "border-transparent text-muted hover:bg-surface hover:text-primary"
                }`}
              >
                <span>{tab.label}</span>
                <span
                  className={`font-mono text-[11px] tabular-nums ${
                    active ? "text-secondary" : "text-muted"
                  }`}
                >
                  {tab.count}
                </span>
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={() => {
              setOauthMessage(null);
              setGoogleModalOpen(true);
            }}
            className="inline-flex h-8 items-center gap-1.5 rounded-full px-2.5 text-xs font-medium text-secondary transition-colors hover:bg-surface hover:text-primary focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2"
          >
            {(googleAuth.connected || googleAuth.reauthRequired) && (
              <StatusDot
                tone={googleAuth.reauthRequired ? "amber" : "mint"}
              />
            )}
            <span>Manage OAuth</span>
            <ArrowUpRight className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
          </button>

          <div ref={filterRef} className="relative">
            <button
              ref={filterTriggerRef}
              type="button"
              aria-label={`Filter by status (${statusFilter})`}
              title="Filter by status"
              aria-haspopup="menu"
              aria-expanded={filterOpen}
              onClick={() => {
                setAddOpen(false);
                setFilterOpen((open) => !open);
              }}
              className={`relative flex h-8 w-8 items-center justify-center rounded-full border transition-colors focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 ${
                filterOpen || isFiltered
                  ? "border-border-strong bg-surface-elevated text-primary"
                  : "border-transparent text-muted hover:bg-surface hover:text-primary"
              }`}
            >
              <ListFilter className="h-3.5 w-3.5" strokeWidth={1.75} />
              {isFiltered && (
                <span
                  aria-hidden="true"
                  className="absolute right-1.5 top-1.5 h-1.5 w-1.5 rounded-full bg-mint"
                />
              )}
            </button>

            {filterOpen && (
              <div
                role="menu"
                aria-label="Status filter"
                className="popover-surface absolute right-0 z-30 mt-2 min-w-[148px] rounded-xl border border-border-strong p-1"
              >
                {FILTER_OPTIONS.map((opt) => {
                  const selected = statusFilter === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      role="menuitemradio"
                      aria-checked={selected}
                      onClick={() => {
                        setStatusFilter(opt.id);
                        setFilterOpen(false);
                        filterTriggerRef.current?.focus();
                      }}
                      className={`flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors hover:bg-surface-elevated focus-visible:outline-2 focus-visible:outline-mint focus-visible:-outline-offset-2 ${
                        selected ? "font-medium text-primary" : "text-secondary"
                      }`}
                    >
                      <span>{opt.label}</span>
                      {selected && (
                        <Check className="h-3.5 w-3.5 text-mint" strokeWidth={2} />
                      )}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
        </div>
      </div>
    </header>
  );
}
