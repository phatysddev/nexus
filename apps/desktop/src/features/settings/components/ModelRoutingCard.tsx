import { RefreshCw } from "lucide-react";
import type { SettingsModel } from "../hooks/useSettings";
import { CatalogRoutingField } from "./CatalogRoutingField";

export function ModelRoutingCard({ model }: { model: SettingsModel }) {
  const {
    providersStatus,
    savingRouting,
    routingError,
    handleUpdatePrivacyRouting,
    refreshOllamaModels,
    loadingOllama,
  } = model;
  if (!providersStatus) return null;
  const { models, routing } = providersStatus;

  const ollamaEmpty = !(
    providersStatus.providers.find((provider) => provider.id === "ollama")?.models.length
  );

  return (
    <section className="mt-8">
      <h2 className="mb-2 text-xs font-medium text-muted">Default models</h2>
      {routingError && (
        <p role="alert" className="mb-2 text-xs text-danger">
          {routingError}
        </p>
      )}
      <div className="divide-y divide-border-subtle border-t border-border-subtle pb-2">
        <CatalogRoutingField
          layout="row"
          label="Primary chat"
          description="Default model for general chat"
          value={models.primary}
          model={model}
          disabled={savingRouting}
          onChange={(value) => void handleUpdatePrivacyRouting({ primaryModel: value })}
        />
        <CatalogRoutingField
          layout="row"
          label="Complex planning"
          description="Multi-step reasoning and orchestration"
          value={models.planning}
          model={model}
          disabled={savingRouting}
          onChange={(value) => void handleUpdatePrivacyRouting({ planningModel: value })}
        />
        <CatalogRoutingField
          layout="row"
          label="Image generation"
          description="Visual assets and conversational edits"
          value={models.imageGen}
          capability="image"
          model={model}
          disabled={savingRouting}
          onChange={(value) => void handleUpdatePrivacyRouting({ imageGenModel: value })}
        />
        <CatalogRoutingField
          layout="row"
          label="Local inference"
          description="Offline execution via Ollama"
          value={routing.localInference}
          providerId="ollama"
          model={model}
          disabled={savingRouting}
          onChange={(value) => void handleUpdatePrivacyRouting({ localInference: value })}
          action={
            <button
              type="button"
              onClick={() => void refreshOllamaModels()}
              disabled={loadingOllama}
              aria-label="Refresh Ollama models"
              title="Refresh Ollama models"
              className={`rounded-lg p-1.5 text-muted transition-opacity hover:bg-surface-elevated/60 hover:text-primary disabled:opacity-40 ${
                ollamaEmpty ? "opacity-100" : "opacity-60 hover:opacity-100"
              }`}
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${loadingOllama ? "animate-spin" : ""}`}
                strokeWidth={1.75}
              />
            </button>
          }
        />
      </div>
    </section>
  );
}
