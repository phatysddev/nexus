import { RefreshCw } from "lucide-react";
import { Card, StatusPill } from "../../../components/ui";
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
        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-primary">
            Default intelligence model
          </span>
          <select
            aria-label="Default intelligence model"
            value={models?.planning ?? "openai/gpt-6.2-sol"}
            disabled={savingRouting || localOnlyActive}
            onChange={(e) =>
              void handleUpdatePrivacyRouting({ planningModel: e.target.value })
            }
            className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs text-primary outline-none focus:border-border-strong disabled:opacity-50"
          >
            {planningOptions.map((id) => (
              <option key={id} value={id} className="bg-surface text-primary">
                {id}
              </option>
            ))}
          </select>
          <p className="text-[11px] text-muted">
            Used for planning tier &amp; multi-step synthesis.
          </p>
        </label>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-primary">
            Default text model
          </span>
          <select
            aria-label="Default text model"
            value={models?.primary ?? "openai/gpt-6.1-terra"}
            disabled={savingRouting || localOnlyActive}
            onChange={(e) =>
              void handleUpdatePrivacyRouting({ primaryModel: e.target.value })
            }
            className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs text-primary outline-none focus:border-border-strong disabled:opacity-50"
          >
            {primaryOptions.map((id) => (
              <option key={id} value={id} className="bg-surface text-primary">
                {id}
              </option>
            ))}
          </select>
          <p className="text-[11px] text-muted">
            Primary chat, prompt enhancement, and tool calling.
          </p>
        </label>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-primary">
            Default image generation model
          </span>
          <select
            aria-label="Default image generation model"
            value={models?.imageGen ?? "openai/gpt-image-2.5-sunburst"}
            disabled={savingRouting || localOnlyActive}
            onChange={(e) =>
              void handleUpdatePrivacyRouting({ imageGenModel: e.target.value })
            }
            className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs text-primary outline-none focus:border-border-strong disabled:opacity-50"
          >
            {imageOptions.map((id) => (
              <option key={id} value={id} className="bg-surface text-primary">
                {id}
              </option>
            ))}
          </select>
          <p className="text-[11px] text-muted">
            Fallback: <span className="font-mono">{models?.imageFallback ?? "gemini/gemini-2.5-flash-image"}</span>
          </p>
        </label>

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
          <select
            id="local-inference-select"
            aria-label="Local inference model"
            value={routing?.localInference ?? "ollama/llama3.2"}
            disabled={savingRouting}
            onChange={(e) =>
              void handleUpdatePrivacyRouting({
                localInference: e.target.value,
              })
            }
            className="h-9 w-full rounded-lg border border-border-subtle bg-canvas px-3 font-mono text-xs text-primary outline-none focus:border-border-strong disabled:opacity-50"
          >
            {localOptions.map((id) => (
              <option key={id} value={id} className="bg-surface text-primary">
                {id}
              </option>
            ))}
          </select>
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
