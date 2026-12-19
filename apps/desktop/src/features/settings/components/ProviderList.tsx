import { Activity, SlidersHorizontal } from "lucide-react";
import { Card, EmptyState, StatusPill } from "../../../components/ui";
import { formatUsd } from "../../../lib/format";
import { type ProviderStatus } from "../../../types";
import { type SettingsModel } from "../hooks/useSettings";

const FALLBACK_PROVIDERS: ProviderStatus[] = [
  {
    id: "openai",
    label: "OpenAI",
    connected: false,
    status: "not_connected",
    enabled: true,
    requiresApiKey: true,
    keySource: null,
    maskedKey: null,
    baseUrl: "https://api.openai.com/v1",
    monthlyCapUsd: 40,
  },
  {
    id: "gemini",
    label: "Google Gemini AI Studio",
    connected: false,
    status: "not_connected",
    enabled: true,
    requiresApiKey: true,
    keySource: null,
    maskedKey: null,
    baseUrl: "https://generativelanguage.googleapis.com/v1beta",
    monthlyCapUsd: 10,
  },
  {
    id: "anthropic",
    label: "Anthropic",
    connected: false,
    status: "not_connected",
    enabled: true,
    requiresApiKey: true,
    keySource: null,
    maskedKey: null,
    baseUrl: "https://api.anthropic.com/v1",
    monthlyCapUsd: 0,
  },
  {
    id: "ollama",
    label: "Ollama (Local)",
    connected: true,
    status: "available",
    enabled: true,
    requiresApiKey: false,
    keySource: null,
    maskedKey: null,
    baseUrl: "http://127.0.0.1:11434",
    monthlyCapUsd: null,
  },
];

function statusBadge(
  p: ProviderStatus,
  ollamaAvailable: boolean | undefined,
  testOk: boolean | undefined,
): { tone: "mint" | "amber" | "neutral"; label: string } {
  if (p.id === "ollama") {
    if (!p.enabled) return { tone: "neutral", label: "Not connected" };
    if (testOk === true || ollamaAvailable === true) {
      return { tone: "mint", label: "Connected" };
    }
    if (testOk === false || ollamaAvailable === false) {
      return { tone: "amber", label: "Not connected" };
    }
    return { tone: "mint", label: "Available" };
  }
  if (p.connected) return { tone: "mint", label: "Connected" };
  return { tone: "neutral", label: "Not connected" };
}

export function ProviderList({ model }: { model: SettingsModel }) {
  const {
    providersStatus,
    testingProvider,
    testResults,
    ollamaModels,
    handleTestConnection,
    setConfiguringProvider,
  } = model;

  const providers = providersStatus?.providers ?? FALLBACK_PROVIDERS;

  return (
    <Card as="section" variant="compact">
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
        Configured Providers
      </div>

      {providers.length === 0 ? (
        <EmptyState
          icon={Activity}
          title="No providers configured"
          description="Configure OpenAI, Gemini, Anthropic, or local Ollama to start routing requests."
          action={{
            label: "Configure provider",
            onClick: () => setConfiguringProvider(FALLBACK_PROVIDERS[0]),
          }}
        />
      ) : (
      <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
        {providers.map((p) => {
          const testResult = testResults[p.id];
          const isTesting = testingProvider === p.id;
          const isOllama = p.id === "ollama";
          const displayMaskedKey = isOllama
            ? p.baseUrl ?? "http://127.0.0.1:11434"
            : testResult?.maskedKey ?? p.maskedKey ?? "Not configured";
          const displayKeySource = testResult?.keySource ?? p.keySource;
          const badge = statusBadge(
            p,
            isOllama ? ollamaModels?.available : undefined,
            testResult?.ok,
          );

          return (
            <div key={p.id} className="px-4 py-3.5">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-[13px] font-medium text-primary">
                      {p.label}
                    </span>
                    <StatusPill tone={badge.tone} dot label={badge.label} />
                    {testResult && (
                      <StatusPill
                        tone={testResult.ok ? "mint" : "danger"}
                        label={
                          testResult.ok
                            ? `Verified · ${testResult.latencyMs}ms`
                            : "Test failed"
                        }
                      />
                    )}
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-2 text-xs text-secondary">
                    <span className="font-mono">{displayMaskedKey}</span>
                    {!isOllama && displayKeySource && (
                      <span className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 text-[11px] text-muted">
                        via {displayKeySource}
                      </span>
                    )}
                    {!isOllama && p.baseUrl && (
                      <span className="truncate font-mono text-[11px] text-muted">
                        {p.baseUrl}
                      </span>
                    )}
                    {isOllama && (
                      <span className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 text-[11px] text-muted">
                        No API key required
                      </span>
                    )}
                  </div>
                </div>

                <div className="flex flex-wrap items-center gap-2.5">
                  {p.monthlyCapUsd !== null && p.monthlyCapUsd !== undefined && (
                    <span className="font-mono text-xs text-secondary">
                      Cap {formatUsd(p.monthlyCapUsd, 0)}/mo
                    </span>
                  )}
                  <button
                    type="button"
                    onClick={() => void handleTestConnection(p.id)}
                    disabled={isTesting}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-surface px-2.5 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
                  >
                    <Activity
                      className="h-3.5 w-3.5 text-mint"
                      strokeWidth={1.75}
                    />
                    <span>{isTesting ? "Testing…" : "Test connection"}</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => setConfiguringProvider(p)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-surface px-2.5 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated"
                  >
                    <SlidersHorizontal
                      className="h-3.5 w-3.5 text-secondary"
                      strokeWidth={1.75}
                    />
                    <span>Configure</span>
                  </button>
                </div>
              </div>

              {isOllama &&
                ollamaModels?.available &&
                ollamaModels.models.length > 0 && (
                  <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                    <span className="text-[11px] text-muted">
                      Installed models:
                    </span>
                    {ollamaModels.models.map((m) => (
                      <span
                        key={m.modelId}
                        className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 font-mono text-[11px] text-secondary"
                      >
                        {m.name}
                        {m.parameterSize ? ` · ${m.parameterSize}` : ""}
                      </span>
                    ))}
                  </div>
                )}

              {testResult && (
                <div
                  className={`mt-2.5 rounded-lg border px-3 py-1.5 font-mono text-[11px] ${
                    testResult.ok
                      ? "border-mint/30 bg-mint-bg text-mint"
                      : "border-danger/30 bg-danger-bg text-danger"
                  }`}
                >
                  {testResult.message}
                  {testResult.ok ? ` · ${testResult.latencyMs}ms` : ""}
                </div>
              )}
            </div>
          );
        })}
      </div>
      )}
    </Card>
  );
}
