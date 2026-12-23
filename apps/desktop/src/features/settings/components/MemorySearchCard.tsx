import { useEffect, useState } from "react";
import { Select, Switch } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import { catalogModels } from "../../../lib/modelCatalog";
import { type EmbeddingProvider } from "../../../types";
import { type SettingsModel } from "../hooks/useSettings";
import {
  SettingsGroup,
  SettingsNumberStepper,
  SettingsRow,
} from "./SettingsPrimitives";

const PROVIDER_OPTIONS: Array<{ value: EmbeddingProvider; label: string }> = [
  { value: "auto", label: "Auto (Prefer Ollama)" },
  { value: "ollama", label: "Ollama (Local)" },
  { value: "openai", label: "OpenAI Embeddings" },
  { value: "gemini", label: "Google Gemini" },
  { value: "disabled", label: "Disabled (Keyword only)" },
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

  useEffect(() => {
    setEmbeddingModelDraft(memory.embeddingModel ?? "");
  }, [memory.embeddingModel]);

  const embeddingModels = catalogModels(
    providersStatus?.providers ?? [],
    localOnlyEnforced
      ? "ollama"
      : memory.embeddingProvider === "auto"
        ? undefined
        : memory.embeddingProvider,
  ).filter(
    (entry) =>
      entry.provider !== "anthropic" && entry.capabilities.includes("embedding"),
  );

  const savedModel = memory.embeddingModel ?? "";
  const catalogSelection = embeddingModels.find(
    (entry) =>
      entry.value === savedModel ||
      (entry.provider === memory.embeddingProvider && entry.id === savedModel),
  );
  const hasOverride = Boolean(savedModel && !catalogSelection);

  return (
    <SettingsGroup
      title="Personal Brain semantic search"
      description="Combine semantic vector search with keyword matching for Personal Brain."
      className="mt-8"
    >
      {memorySearchError && (
        <p role="alert" className="py-2 text-xs text-danger">
          {collapseEmbeddedHomePaths(memorySearchError)}
        </p>
      )}

      <SettingsRow
        label="Enable semantic vector search"
        description="Rank Personal Brain results using both meaning and exact keywords."
        control={
          <Switch
            checked={memory.semanticSearchEnabled}
            disabled={savingMemorySearch}
            label="Enable semantic vector search"
            hideLabel
            onChange={(next) =>
              void handleUpdateMemorySearch({ semanticSearchEnabled: next })
            }
          />
        }
      />

      <SettingsRow
        label="Embedding provider"
        control={
          <Select
            ariaLabel="Embedding provider"
            size="sm"
            align="right"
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
            className="w-[220px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
          />
        }
      />

      <SettingsRow
        label="Embedding model"
        control={
          <Select
            ariaLabel="Embedding model"
            size="sm"
            align="right"
            mono
            value={
              catalogSelection?.value ??
              (hasOverride ? "custom" : embeddingModels.length ? "" : "empty")
            }
            placeholder="No models configured"
            disabled={savingMemorySearch}
            onChange={(value) => {
              if (value === "custom") {
                setShowOverride(true);
                return;
              }
              setShowOverride(false);
              void handleUpdateMemorySearch(
                value
                  ? { embeddingModel: value }
                  : { clearEmbeddingModel: true },
              );
            }}
            options={[
              { value: "", label: "None (unset)" },
              ...embeddingModels.map((entry) => ({
                value: entry.value,
                label: entry.value,
                mono: true,
              })),
              {
                value: "custom",
                label: "Custom model ID",
                badge: hasOverride ? "Override" : undefined,
              },
            ]}
            className="w-[220px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
          />
        }
      >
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
                void handleUpdateMemorySearch(
                  trimmed
                    ? { embeddingModel: trimmed }
                    : { clearEmbeddingModel: true },
                );
              }
            }}
            className="mt-2 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
          />
        )}
      </SettingsRow>

      <SettingsRow
        label="Top-K results"
        description="Maximum number of memory chunks retrieved per query (1–50)."
        control={
          <SettingsNumberStepper
            ariaLabel="Top-K results"
            min={1}
            max={50}
            step={1}
            disabled={savingMemorySearch}
            value={memory.topK}
            onChange={(next) => void handleUpdateMemorySearch({ topK: next })}
          />
        }
      />

      {localOnlyEnforced && (
        <p className="py-2.5 text-xs text-muted">
          Local-only mode is active: embeddings use local Ollama only and fall back to keyword search if unavailable.
        </p>
      )}
    </SettingsGroup>
  );
}
