import { Activity } from "lucide-react";
import { Card, StatusPill } from "../../../components/ui";
import { formatUsd } from "../../../lib/format";
import { type SettingsModel } from "../hooks/useSettings";

export function ProviderList({ model }: { model: SettingsModel }) {
  const { providersStatus, testingProvider, testResults, handleTestConnection } = model;
  return (
    <Card as="section" variant="compact">
      <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
        Configured Providers
      </div>

      <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
        {(
          providersStatus?.providers ?? [
            {
              id: "openai",
              label: "OpenAI",
              connected: false,
              keySource: null,
              maskedKey: null,
              baseUrl: null,
              monthlyCapUsd: 40,
            },
            {
              id: "gemini",
              label: "Google Gemini AI Studio",
              connected: false,
              keySource: null,
              maskedKey: null,
              baseUrl: null,
              monthlyCapUsd: 10,
            },
          ]
        ).map((p) => {
          const testResult = testResults[p.id];
          const isTesting = testingProvider === p.id;
          const displayMaskedKey =
            testResult?.maskedKey ?? p.maskedKey ?? "Not configured";
          const displayKeySource = testResult?.keySource ?? p.keySource;
          return (
            <div key={p.id} className="px-4 py-3.5">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="min-w-0">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-[13px] font-medium text-primary">
                      {p.label}
                    </span>
                    <StatusPill
                      tone={p.connected ? "mint" : "amber"}
                      dot
                      label={p.connected ? "Connected" : "No API key"}
                    />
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
                    <span className="font-mono">
                      {displayMaskedKey}
                    </span>
                    {displayKeySource && (
                      <span className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 text-[11px] text-muted">
                        via {displayKeySource}
                      </span>
                    )}
                    {p.baseUrl && (
                      <span className="truncate font-mono text-[11px] text-muted">
                        {p.baseUrl}
                      </span>
                    )}
                  </div>
                </div>

                <div className="flex items-center gap-3">
                  {p.monthlyCapUsd !== null && (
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
                    <span>
                      {isTesting ? "Testing…" : "Test connection"}
                    </span>
                  </button>
                </div>
              </div>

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
    </Card>
  );
}
