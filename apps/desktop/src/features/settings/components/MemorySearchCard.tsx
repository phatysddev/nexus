import { catalogModels } from "../../../lib/modelCatalog";
import { useEffect, useState } from "react";
import { Lock, Sparkles } from "lucide-react";
import { Card, Select, StatusPill, ToggleSwitch } from "../../../components/ui";
import { type EmbeddingProvider } from "../../../types";
import { type SettingsModel } from "../hooks/useSettings";

const PROVIDER_OPTIONS: Array<{ value: EmbeddingProvider; label: string }> = [
  { value: "auto", label: "Auto (Prefer Ollama local)" },
  { value: "ollama", label: "Ollama (Local)" },
  { value: "openai", label: "OpenAI Embeddings" },
  { value: "gemini", label: "Google Gemini Embeddings" },
  { value: "disabled", label: "Disabled (FTS5 Keyword Only)" },
];

export function MemorySearchCard({ model }: { model: SettingsModel }) {
  const {
    providersStatus,
    savingMemorySearch,
    memorySearchError,
    handleUpdateMemorySearch,
  } = model;

  const memory = providersStatus?.memory ?? {
    semanticSearchEnabled: true,
    embeddingProvider: "auto" as EmbeddingProvider,
    embeddingModel: null,
    chunkSizeChars: 1200,
    chunkOverlapChars: 200,
    topK: 5,
    minScore: 0.25,
    maxContextTokens: 2000,
  };

  const localOnlyEnforced = Boolean(
    providersStatus?.privacy?.localOnlyRequests ||
      providersStatus?.privacy?.cloudModelUsage === false,
  );

  const [embeddingModelDraft, setEmbeddingModelDraft] = useState(
    memory.embeddingModel ?? "",
  );
  const [showOverride, setShowOverride] = useState(false);
  const [topKDraft, setTopKDraft] = useState(String(memory.topK));

  useEffect(() => {
    setEmbeddingModelDraft(memory.embeddingModel ?? "");
    setTopKDraft(String(memory.topK));
  }, [memory.embeddingModel, memory.topK]);

  const embeddingModels = catalogModels(
    providersStatus?.providers ?? [],
    localOnlyEnforced ? "ollama" : memory.embeddingProvider === "auto" ? undefined : memory.embeddingProvider,
  ).filter((entry) => entry.provider !== "anthropic" && entry.capabilities.includes("embedding"));

  const savedModel = memory.embeddingModel ?? "";
  const catalogSelection = embeddingModels.find((entry) =>
    entry.value === savedModel || (entry.provider === memory.embeddingProvider && entry.id === savedModel),
  );
  const hasOverride = Boolean(savedModel && !catalogSelection);

  return (
    <Card as="section" variant="form">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
            <Sparkles className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
            <span>Personal Brain Semantic Search</span>
          </div>
          <p className="mt-0.5 text-xs text-secondary">
            Configure local{" "}
            <code className="font-mono text-primary">sqlite-vec</code> +{" "}
            <code className="font-mono text-primary">FTS5</code> hybrid
            retrieval and embedding provider routing.
          </p>
        </div>
        <StatusPill
          tone={
            !memory.semanticSearchEnabled ||
            memory.embeddingProvider === "disabled"
              ? "neutral"
              : "mint"
          }
          dot={memory.semanticSearchEnabled}
          label={
            !memory.semanticSearchEnabled
              ? "FTS5 Keyword Only"
              : `Provider: ${memory.embeddingProvider}`
          }
        />
      </div>

      {memorySearchError && (
        <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
          {memorySearchError}
        </div>
      )}

      <div className="flex items-center justify-between gap-4 rounded-xl border border-border-subtle bg-canvas px-4 py-3">
        <div className="min-w-0">
          <div className="text-[13px] font-medium text-primary">
            Enable semantic vector search
          </div>
          <p className="mt-0.5 text-xs text-secondary">
            Combines <code className="font-mono text-primary">sqlite-vec</code>{" "}
            similarity with SQLite{" "}
            <code className="font-mono text-primary">FTS5</code> BM25 via
            Reciprocal Rank Fusion.
          </p>
        </div>
        <ToggleSwitch
          checked={memory.semanticSearchEnabled}
          disabled={savingMemorySearch}
          onChange={(next) =>
            void handleUpdateMemorySearch({ semanticSearchEnabled: next })
          }
          label="Enable semantic vector search"
          className="[&>span:last-child]:sr-only"
        />
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <div className="space-y-1.5">
          <label className="block text-[11px] font-medium text-secondary">
            Embedding Provider
          </label>
          <Select
            ariaLabel="Embedding provider"
            value={memory.embeddingProvider}
            disabled={savingMemorySearch}
            onChange={(val) =>
              void handleUpdateMemorySearch({
                embeddingProvider: val as EmbeddingProvider,
              })
            }
            options={PROVIDER_OPTIONS.map((opt) => ({
              value: opt.value,
              label: opt.label,
            }))}
          />
        </div>

        <div className="space-y-1.5">
          <div className="text-[11px] font-medium text-secondary">Embedding Model</div>
          <Select
            ariaLabel="Embedding model"
            value={catalogSelection?.value ?? (hasOverride ? "custom" : embeddingModels.length ? "" : "empty")}
            placeholder="No models configured"
            disabled={savingMemorySearch}
            onChange={(value) => {
              if (value === "custom") {
                setShowOverride(true);
                return;
              }
              setShowOverride(false);
              void handleUpdateMemorySearch(value ? { embeddingModel: value } : { clearEmbeddingModel: true });
            }}
            options={[
              { value: "", label: "None (unset)" },
              ...embeddingModels.map((entry) => ({ value: entry.value, label: entry.value, mono: true })),
              { value: "custom", label: "Custom model ID", badge: hasOverride ? "Override" : undefined },
            ]}
          />
          {(showOverride || hasOverride) && (
            <input
              aria-label="Custom embedding model ID"
              value={embeddingModelDraft}
              placeholder="provider/model-id"
              disabled={savingMemorySearch}
              onChange={(event) => setEmbeddingModelDraft(event.target.value)}
              onBlur={() => {
                const trimmed = embeddingModelDraft.trim();
                if (trimmed !== savedModel) {
                  void handleUpdateMemorySearch(trimmed ? { embeddingModel: trimmed } : { clearEmbeddingModel: true });
                }
              }}
              className="w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
            />
          )}
        </div>

        <label className="block space-y-1.5">
          <span className="text-[11px] font-medium text-secondary">
            Top-K Results
          </span>
          <input
            type="number"
            min={1}
            max={50}
            value={topKDraft}
            disabled={savingMemorySearch}
            onChange={(e) => setTopKDraft(e.target.value)}
            onBlur={() => {
              const parsed = Number.parseInt(topKDraft, 10);
              if (!Number.isNaN(parsed) && parsed >= 1 && parsed !== memory.topK) {
                void handleUpdateMemorySearch({ topK: parsed });
              } else {
                setTopKDraft(String(memory.topK));
              }
            }}
            className="w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
          />
        </label>
      </div>

      {localOnlyEnforced && (
        <div className="flex items-start gap-2 rounded-lg border border-mint/30 bg-mint-bg px-3 py-2 text-xs text-primary">
          <Lock className="mt-0.5 h-3.5 w-3.5 shrink-0 text-mint" strokeWidth={1.75} />
          <span>
            Local-only privacy mode is active: Personal Brain embeddings use
            local Ollama only and fall back to SQLite FTS5 if unavailable.
          </span>
        </div>
      )}
    </Card>
  );
}
