import { RefreshCw } from "lucide-react";
import { Card, Select, StatusPill } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";

const PLANNING_OPTIONS = [
  "openai/gpt-6.2-sol",
  "openai/gpt-6.1-terra",
  "anthropic/claude-sonnet-4-20250514",
  "anthropic/claude-3-7-sonnet-latest",
  "gemini/gemini-3.8-flash",
];

const PRIMARY_OPTIONS = [
  "openai/gpt-6.1-terra",
  "openai/gpt-6-luna",
  "anthropic/claude-3-5-sonnet-latest",
  "anthropic/claude-3-5-haiku-latest",
  "gemini/gemini-2.5-flash-lite",
  "gemini/gemini-3.8-flash",
];

const IMAGE_OPTIONS = [
  "openai/gpt-image-2.5-sunburst",
  "openai/gpt-image-2.5-flare",
  "openai/gpt-image-2",
  "gemini/gemini-2.5-flash-image",
];

function withCurrent(options: string[], current?: string | null): string[] {
  const list = [...options];
  if (current && !list.includes(current)) {
    list.unshift(current);
  }
  return list;
}

export function ModelRoutingCard({ model }: { model: SettingsModel }) {
  const {
    providersStatus,
    ollamaModels,
    loadingOllama,
    savingRouting,
    routingError,
    refreshOllamaModels,
    handleUpdatePrivacyRouting,
  } = model;

  const models = providersStatus?.models;
  const routing = providersStatus?.routing;
  const privacy = providersStatus?.privacy;
  const localOnlyActive = Boolean(
    privacy?.localOnlyRequests || privacy?.cloudModelUsage === false,
  );

  const discoveredLocal = (ollamaModels?.models ?? []).map((m) => m.modelId);
  const localOptions = withCurrent(
    Array.from(new Set([...discoveredLocal, "ollama/llama3.2"])),
    routing?.localInference,
  );
  const planningOptions = withCurrent(
    [...PLANNING_OPTIONS, ...discoveredLocal],
    models?.planning,
  );
  const primaryOptions = withCurrent(
    [...PRIMARY_OPTIONS, ...discoveredLocal],
    models?.primary,
  );
  const imageOptions = withCurrent(IMAGE_OPTIONS, models?.imageGen);

  return (
    <Card as="section" variant="form">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Model Routing & Defaults
          </div>
          <p className="mt-0.5 text-xs text-secondary">
            Choose default cloud intelligence, text, image generation, and local
            Ollama inference models.
          </p>
        </div>
        {localOnlyActive && (
          <StatusPill tone="mint" dot label="Local-only enforced" />
        )}
      </div>

      {routingError && (
        <div className="rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger">
          {routingError}
        </div>
      )}

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
        <div className="space-y-1.5">
          <label
            htmlFor="planning-model-select"
            className="block text-xs font-medium text-primary"
          >
            Default intelligence model
          </label>
          <Select
            id="planning-model-select"
            ariaLabel="Default intelligence model"
            mono
            value={models?.planning ?? "openai/gpt-6.2-sol"}
            disabled={savingRouting || localOnlyActive}
            onChange={(val) =>
              void handleUpdatePrivacyRouting({ planningModel: val })
            }
            options={planningOptions.map((id) => ({ value: id, label: id, mono: true }))}
          />
          <p className="text-[11px] text-muted">
            Used for planning tier &amp; multi-step synthesis.
          </p>
        </div>

        <div className="space-y-1.5">
          <label
            htmlFor="primary-model-select"
            className="block text-xs font-medium text-primary"
          >
            Default text model
          </label>
          <Select
            id="primary-model-select"
            ariaLabel="Default text model"
            mono
            value={models?.primary ?? "openai/gpt-6.1-terra"}
            disabled={savingRouting || localOnlyActive}
            onChange={(val) =>
              void handleUpdatePrivacyRouting({ primaryModel: val })
            }
            options={primaryOptions.map((id) => ({ value: id, label: id, mono: true }))}
          />
          <p className="text-[11px] text-muted">
            Primary chat, prompt enhancement, and tool calling.
          </p>
        </div>

        <div className="space-y-1.5">
          <label
            htmlFor="image-model-select"
            className="block text-xs font-medium text-primary"
          >
            Default image generation model
          </label>
          <Select
            id="image-model-select"
            ariaLabel="Default image generation model"
            mono
            value={models?.imageGen ?? "openai/gpt-image-2.5-sunburst"}
            disabled={savingRouting || localOnlyActive}
            onChange={(val) =>
              void handleUpdatePrivacyRouting({ imageGenModel: val })
            }
            options={imageOptions.map((id) => ({ value: id, label: id, mono: true }))}
          />
          <p className="text-[11px] text-muted">
            Fallback: <span className="font-mono">{models?.imageFallback ?? "gemini/gemini-2.5-flash-image"}</span>
          </p>
        </div>

        <div className="space-y-1.5">
          <div className="flex items-center justify-between gap-2">
            <label
              htmlFor="local-inference-select"
              className="text-xs font-medium text-primary"
            >
              Local inference model
            </label>
            <button
              type="button"
              onClick={() => void refreshOllamaModels()}
              disabled={loadingOllama}
              className="inline-flex items-center gap-1 text-[11px] text-mint hover:underline disabled:opacity-50"
            >
              <RefreshCw
                className={`h-3 w-3 ${loadingOllama ? "animate-spin" : ""}`}
                strokeWidth={1.75}
              />
              <span>{loadingOllama ? "Scanning…" : "Refresh Ollama"}</span>
            </button>
          </div>
          <Select
            id="local-inference-select"
            ariaLabel="Local inference model"
            mono
            value={routing?.localInference ?? "ollama/llama3.2"}
            disabled={savingRouting}
            onChange={(val) =>
              void handleUpdatePrivacyRouting({
                localInference: val,
              })
            }
            options={localOptions.map((id) => ({ value: id, label: id, mono: true }))}
          />
          <p className="text-[11px] text-muted">
            {ollamaModels?.available
              ? `${ollamaModels.models.length} local model(s) discovered via Ollama`
              : "Target model when Local-only mode is active."}
          </p>
        </div>
      </div>
    </Card>
  );
}
