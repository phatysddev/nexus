import { useEffect, useId, useMemo, useState } from "react";
import { Activity, Loader2, RefreshCw, Search, X } from "lucide-react";
import { inferCapability } from "../../../lib/modelCatalog";
import { redactSecrets } from "../../../lib/redact";
import type {
  CatalogModel,
  ModelCapability,
  ModelPingResult,
  ProviderStatus,
} from "../../../types/settings";
import { listProviderModels, pingProviderModel } from "../api";

const CAP_TAGS = [
  ["text", "Text"],
  ["image", "Image"],
  ["embedding", "Embed"],
] as const;

type FilterValue = "all" | ModelCapability;

const FILTER_OPTIONS: ReadonlyArray<readonly [FilterValue, string]> = [
  ["all", "All"],
  ["text", "Text"],
  ["image", "Image"],
  ["embedding", "Embed"],
];

function pickPingCapability(
  selected: ModelCapability[],
  filterCap: FilterValue,
): ModelCapability {
  if (filterCap !== "all" && selected.includes(filterCap)) {
    return filterCap;
  }
  if (selected.includes("text")) return "text";
  if (selected.includes("image")) return "image";
  if (selected.includes("embedding")) return "embedding";
  return "text";
}

function parseEmbedDim(detail: string | null): string | null {
  if (!detail) return null;
  const match = /^(\d+)\s*dim$/i.exec(detail.trim());
  return match ? `${match[1]}d` : null;
}

function formatPingTitle(result: ModelPingResult): string {
  const parts = [`${result.probeKind} · ${result.latencyMs}ms`];
  if (result.detail) parts.push(result.detail);
  if (result.inputTokens !== null || result.outputTokens !== null) {
    parts.push(`${result.inputTokens ?? 0} in / ${result.outputTokens ?? 0} out tok`);
  }
  return parts.join(" · ");
}

function InlineCapabilityToggles({
  label,
  selected,
  onChange,
  disabled,
  compact = false,
}: {
  label: string;
  selected: ModelCapability[];
  onChange: (tags: ModelCapability[]) => void;
  disabled: boolean;
  compact?: boolean;
}) {
  return (
    <div role="group" aria-label={label} className="flex shrink-0 items-center gap-1">
      {CAP_TAGS.map(([tag, name]) => {
        const pressed = selected.includes(tag);
        return (
          <button
            key={tag}
            type="button"
            disabled={disabled}
            aria-pressed={pressed}
            onClick={() =>
              onChange(
                pressed ? selected.filter((item) => item !== tag) : [...selected, tag],
              )
            }
            className={`rounded px-1.5 py-0.5 text-[11px] font-medium transition-colors disabled:opacity-40 ${
              compact
                ? pressed
                  ? "bg-mint-bg/60 text-mint"
                  : "text-muted hover:text-secondary"
                : pressed
                  ? "bg-mint-bg text-mint"
                  : "bg-surface-recessed text-muted hover:text-secondary"
            }`}
          >
            {name}
          </button>
        );
      })}
    </div>
  );
}

export function ModelCatalogEditor({
  provider,
  models,
  savedIds,
  baseUrl,
  apiKeyOverride,
  inTauri,
  onChange,
  disabled,
  cloudBlocked,
  syncing,
  setSyncing,
}: {
  provider: ProviderStatus;
  models: CatalogModel[];
  savedIds: Set<string>;
  baseUrl: string | null;
  apiKeyOverride: string | null;
  inTauri: boolean;
  onChange: React.Dispatch<React.SetStateAction<CatalogModel[]>>;
  disabled: boolean;
  cloudBlocked: boolean;
  syncing: boolean;
  setSyncing: (value: boolean) => void;
}) {
  const inputId = useId();
  const [input, setInput] = useState("");
  const [capabilities, setCapabilities] = useState<ModelCapability[]>();
  const [hint, setHint] = useState("");
  const [syncMessage, setSyncMessage] = useState("");
  const [filterQuery, setFilterQuery] = useState("");
  const [filterCap, setFilterCap] = useState<FilterValue>("all");
  const [pingingKeys, setPingingKeys] = useState<Record<string, boolean>>({});
  const [pingResults, setPingResults] = useState<Record<string, ModelPingResult>>({});

  useEffect(() => {
    setPingResults({});
  }, [baseUrl, apiKeyOverride]);

  const prefix = `${provider.id}/`;
  const showFilters = models.length >= 6;

  const filteredModels = useMemo(() => {
    const q = filterQuery.trim().toLowerCase();
    return models.filter((entry) => {
      if (filterCap !== "all" && !entry.capabilities.includes(filterCap)) {
        return false;
      }
      if (!q) return true;
      return entry.id.toLowerCase().includes(q);
    });
  }, [filterCap, filterQuery, models]);

  function add(raw: string) {
    const seen = new Set(models.map(({ id }) => id));
    const additions: CatalogModel[] = [];
    const problems = new Set<string>();
    for (const part of raw.split(/[,\r\n]+/).filter((item) => item.trim())) {
      let id = part.trim();
      while (id.startsWith(prefix)) id = id.slice(prefix.length);
      if (!id || /[\s\p{Cc}]/u.test(id) || /\p{Cc}/u.test(part) || redactSecrets(id) !== id) {
        problems.add("Invalid model ID");
      } else if (seen.has(id)) {
        problems.add("Already in catalog");
      } else {
        seen.add(id);
        additions.push({ id, capabilities: capabilities ?? [inferCapability(id)] });
      }
    }
    if (additions.length) {
      onChange([...models, ...additions]);
      setCapabilities(undefined);
    }
    setHint([...problems].join(" · ") || (additions.length ? "" : "Enter a Model ID"));
    setInput("");
  }

  async function sync() {
    setSyncing(true);
    setSyncMessage("");
    try {
      const found = await listProviderModels(provider.id, true);
      const saved = new Set(provider.models.map(({ id }) => id));
      onChange((current) => {
        const keeping = new Set([...saved, ...current.map(({ id }) => id)]);
        return [...current, ...found.filter(({ id }) => !keeping.has(id))];
      });
      setSyncMessage("Catalog refreshed. Save changes to keep new models.");
    } catch (error) {
      setSyncMessage(redactSecrets(String(error)));
    } finally {
      setSyncing(false);
    }
  }

  async function pingModel(id: string, capability: ModelCapability) {
    const key = `${provider.id}:${id}:${capability}`;
    if (pingingKeys[key]) return;
    if (!inTauri) {
      setPingResults((prev) => ({
        ...prev,
        [key]: {
          ok: false,
          modelId: id,
          capability,
          latencyMs: 0,
          probeKind: capability === "image" ? "metadata" : capability === "embedding" ? "embedding" : "chat",
          httpStatus: null,
          detail: "Ping requires the Tauri desktop runtime.",
          inputTokens: null,
          outputTokens: null,
        },
      }));
      return;
    }

    setPingingKeys((prev) => ({ ...prev, [key]: true }));
    try {
      const res = await pingProviderModel({
        provider: provider.id,
        modelId: id,
        capability,
        baseUrl,
        apiKeyOverride,
      });
      setPingResults((prev) => ({ ...prev, [key]: res }));
    } catch (error) {
      const detail = redactSecrets(String(error));
      setPingResults((prev) => ({
        ...prev,
        [key]: {
          ok: false,
          modelId: id,
          capability,
          latencyMs: 0,
          probeKind: capability === "image" ? "metadata" : capability === "embedding" ? "embedding" : "chat",
          httpStatus: null,
          detail,
          inputTokens: null,
          outputTokens: null,
        },
      }));
    } finally {
      setPingingKeys((prev) => {
        const next = { ...prev };
        delete next[key];
        return next;
      });
    }
  }

  return (
    <section className="mt-8 space-y-3">
      <div className="flex items-center justify-between gap-3">
        <label htmlFor={inputId} className="text-xs font-medium text-muted">
          Model catalog{" "}
          <span className="font-mono tabular-nums">({models.length})</span>
        </label>
        <button
          type="button"
          disabled={disabled || syncing || cloudBlocked || !provider.enabled}
          onClick={() => void sync()}
          className="inline-flex items-center gap-1.5 rounded-lg px-2 py-1 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:cursor-not-allowed disabled:opacity-45"
        >
          <RefreshCw
            className={`h-3.5 w-3.5 ${syncing ? "animate-spin" : ""}`}
            strokeWidth={1.75}
          />
          <span>{syncing ? "Syncing…" : "Sync"}</span>
        </button>
      </div>

      {/* Add row */}
      <div className="flex flex-wrap items-center gap-2">
        <input
          id={inputId}
          aria-label="Model ID"
          value={input}
          disabled={disabled}
          onChange={(event) => {
            setInput(event.target.value);
            setHint("");
          }}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.nativeEvent.isComposing) {
              event.preventDefault();
              add(input);
            }
          }}
          onPaste={(event) => {
            const value = event.clipboardData.getData("text");
            if (/[,\r\n]/.test(value)) {
              event.preventDefault();
              add(value);
            }
          }}
          placeholder="Add model ID (comma-separated supported)"
          className="h-8 min-w-[200px] flex-1 rounded-lg border border-border-subtle bg-surface-recessed px-3 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong disabled:opacity-50"
        />
        <InlineCapabilityToggles
          label="New model capabilities"
          selected={capabilities ?? [inferCapability(input)]}
          onChange={setCapabilities}
          disabled={disabled}
        />
        <button
          type="button"
          disabled={disabled}
          onClick={() => add(input)}
          className="h-8 shrink-0 rounded-lg border border-border-subtle bg-surface px-3 text-xs font-medium text-primary transition-colors hover:border-border-strong hover:bg-surface-elevated disabled:opacity-50"
        >
          Add
        </button>
      </div>

      {hint && (
        <p role="status" className="text-xs text-secondary">
          {hint}
        </p>
      )}
      {cloudBlocked && (
        <p className="text-xs text-muted">
          Cloud sync, connection testing, and model pings are blocked in Local-only mode.
        </p>
      )}
      {syncMessage && (
        <p role="status" className="text-xs text-secondary">
          {syncMessage}
        </p>
      )}

      {/* Search & capability filter bar for larger catalogs */}
      {showFilters && (
        <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
          <div className="flex h-8 min-w-[200px] flex-1 items-center gap-2 rounded-full border border-border-subtle bg-surface-recessed px-2.5 focus-within:border-border-strong">
            <Search className="h-3.5 w-3.5 shrink-0 text-muted" strokeWidth={1.75} />
            <input
              type="text"
              value={filterQuery}
              onChange={(event) => setFilterQuery(event.target.value)}
              placeholder={`Filter ${models.length} models...`}
              aria-label={`Filter ${models.length} models`}
              className="min-w-0 flex-1 bg-transparent text-xs text-primary placeholder:text-muted outline-none"
            />
            {filterQuery && (
              <button
                type="button"
                onClick={() => setFilterQuery("")}
                aria-label="Clear model filter"
                className="rounded-full p-0.5 text-muted hover:text-primary"
              >
                <X className="h-3 w-3" strokeWidth={1.75} />
              </button>
            )}
          </div>

          <div
            role="group"
            aria-label="Filter models by capability"
            className="flex shrink-0 items-center gap-1"
          >
            {FILTER_OPTIONS.map(([val, label]) => {
              const active = filterCap === val;
              return (
                <button
                  key={val}
                  type="button"
                  aria-pressed={active}
                  onClick={() => setFilterCap(val)}
                  className={`rounded-full px-2.5 py-1 text-xs transition-colors ${
                    active
                      ? "bg-surface-elevated font-medium text-primary"
                      : "text-muted hover:text-secondary"
                  }`}
                >
                  {label}
                </button>
              );
            })}
          </div>
        </div>
      )}

      {/* Flat hairline model list */}
      {filteredModels.length > 0 ? (
        <ul className="max-h-[380px] divide-y divide-border-subtle overflow-y-auto border-t border-border-subtle">
          {filteredModels.map(({ id, capabilities: selected }) => {
            const isNew = !savedIds.has(id);
            const pingCap = pickPingCapability(selected, filterCap);
            const pingKey = `${provider.id}:${id}:${pingCap}`;
            const pinging = Boolean(pingingKeys[pingKey]);
            const result = pingResults[pingKey];
            const isBlocked = Boolean(
              result && !result.ok && /local-only/i.test(result.detail ?? ""),
            );
            const dimLabel = result?.ok && result.probeKind === "embedding"
              ? parseEmbedDim(result.detail)
              : null;

            return (
              <li
                key={id}
                className="group flex items-center justify-between gap-2 py-2.5"
              >
                <div className="flex min-w-0 flex-1 items-center gap-2">
                  {isNew && (
                    <span
                      className="h-1.5 w-1.5 shrink-0 rounded-full bg-mint"
                      title="Unsaved addition"
                    />
                  )}
                  <span
                    title={id}
                    className={`truncate font-mono text-xs ${
                      isNew ? "text-mint" : "text-primary"
                    }`}
                  >
                    {id}
                  </span>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  <InlineCapabilityToggles
                    label={`Capabilities for ${id}`}
                    selected={selected}
                    disabled={disabled}
                    compact
                    onChange={(next) => {
                      setPingResults((prev) => {
                        const copy = { ...prev };
                        const rowPrefix = `${provider.id}:${id}:`;
                        for (const k of Object.keys(copy)) {
                          if (k.startsWith(rowPrefix)) delete copy[k];
                        }
                        return copy;
                      });
                      onChange(
                        models.map((entry) =>
                          entry.id === id ? { ...entry, capabilities: next } : entry,
                        ),
                      );
                    }}
                  />

                  <div className="flex w-[92px] shrink-0 items-center justify-end">
                    {pinging ? (
                      <button
                        type="button"
                        disabled
                        aria-label={`Pinging ${id}`}
                        className="inline-flex h-6 w-6 items-center justify-center rounded text-muted"
                      >
                        <Loader2 className="h-[13px] w-[13px] animate-spin" strokeWidth={1.75} />
                      </button>
                    ) : result ? (
                      <button
                        type="button"
                        disabled={disabled}
                        onClick={() => void pingModel(id, pingCap)}
                        aria-label={`Re-ping ${id}`}
                        title={formatPingTitle(result)}
                        className={`truncate rounded px-1 py-0.5 font-mono text-[11px] tabular-nums transition-opacity hover:opacity-80 disabled:opacity-40 ${
                          result.ok
                            ? "text-mint"
                            : isBlocked
                              ? "text-amber"
                              : "text-danger"
                        }`}
                      >
                        {result.ok
                          ? result.probeKind === "metadata"
                            ? "OK · $0"
                            : dimLabel
                              ? `${dimLabel} · ${result.latencyMs}ms`
                              : `${result.latencyMs}ms`
                          : isBlocked
                            ? "Blocked"
                            : result.httpStatus
                              ? String(result.httpStatus)
                              : "Fail"}
                      </button>
                    ) : (
                      <button
                        type="button"
                        disabled={disabled}
                        onClick={() => void pingModel(id, pingCap)}
                        aria-label={`Ping ${id}`}
                        title={`Ping ${id} (${pingCap})`}
                        className="inline-flex h-6 w-6 items-center justify-center rounded text-muted transition-colors hover:bg-surface-elevated hover:text-primary disabled:opacity-40"
                      >
                        <Activity className="h-[13px] w-[13px]" strokeWidth={1.75} />
                      </button>
                    )}
                  </div>

                  <button
                    type="button"
                    aria-label={`Remove ${id}`}
                    disabled={disabled}
                    onClick={() => onChange(models.filter((entry) => entry.id !== id))}
                    className="rounded p-1 text-muted opacity-0 transition-opacity hover:bg-surface-elevated hover:text-primary focus-visible:opacity-100 group-hover:opacity-100 disabled:opacity-30"
                  >
                    <X className="h-3.5 w-3.5" strokeWidth={1.75} />
                  </button>
                </div>
              </li>
            );
          })}
        </ul>
      ) : models.length > 0 ? (
        <p className="border-t border-border-subtle py-6 text-center text-xs text-muted">
          No models match your filter.
        </p>
      ) : (
        <p className="border-t border-border-subtle py-6 text-center text-xs text-muted">
          No models added yet. Enter a Model ID above or sync from provider.
        </p>
      )}
    </section>
  );
}
