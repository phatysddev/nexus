import { useState } from "react";
import { Activity, FolderOpen, RefreshCw, ShieldCheck } from "lucide-react";
import {
  type BudgetStatus,
  type ProvidersStatus,
  type ProviderTestResult,
  isTauriRuntime,
  openConfigDir,
  testProviderConnection,
} from "../lib/nexus";
import {
  findSettingsItem,
  SETTINGS_GROUPS,
  type SettingsSection,
} from "../routes";
import { BudgetBar, PolicyBadge, StatusPill } from "../components/ui";
import { NotificationsSettingsPanel } from "./NotificationsSettingsPanel";
import { PluginsSettingsPanel } from "./PluginsSettingsPanel";

interface SettingsViewProps {
  activeSection: SettingsSection;
  onSelectSection: (section: SettingsSection) => void;
  coreVersion?: string | null;
  budget: BudgetStatus[];
  providersStatus: ProvidersStatus | null;
  onRefreshTelemetry: () => Promise<void>;
}

const PROVIDER_DISPLAY: Record<string, string> = {
  openai: "OpenAI",
  gemini: "Google Gemini AI Studio",
};

export function SettingsView({
  activeSection,
  onSelectSection,
  coreVersion,
  budget,
  providersStatus,
  onRefreshTelemetry,
}: SettingsViewProps) {
  const currentItem = findSettingsItem(activeSection);
  const inTauri = isTauriRuntime();
  const [testingProvider, setTestingProvider] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<
    Record<string, ProviderTestResult>
  >({});

  async function handleOpenConfigFolder() {
    if (!inTauri) return;
    await openConfigDir().catch(() => {});
  }

  async function handleTestConnection(providerId: string) {
    if (!inTauri) {
      setTestResults((prev) => ({
        ...prev,
        [providerId]: {
          provider: providerId,
          ok: false,
          statusCode: null,
          latencyMs: 0,
          keySource: null,
          maskedKey: null,
          message: "Testing connections requires the Tauri desktop runtime.",
        },
      }));
      return;
    }

    setTestingProvider(providerId);
    try {
      const result = await testProviderConnection(providerId);
      setTestResults((prev) => ({ ...prev, [providerId]: result }));
      await onRefreshTelemetry();
    } catch (err) {
      setTestResults((prev) => ({
        ...prev,
        [providerId]: {
          provider: providerId,
          ok: false,
          statusCode: null,
          latencyMs: 0,
          keySource: null,
          maskedKey: null,
          message: String(err),
        },
      }));
    } finally {
      setTestingProvider(null);
    }
  }

  return (
    <div className="flex min-h-0 flex-1 overflow-hidden">
      {/* Secondary Settings Sidebar */}
      <aside className="w-[210px] shrink-0 overflow-y-auto border-r border-border-subtle bg-sidebar px-3 py-5">
        <div className="space-y-5">
          {SETTINGS_GROUPS.map((group) => (
            <div key={group.label}>
              <div className="mb-1.5 px-2.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
                {group.label}
              </div>
              <nav className="space-y-0.5" aria-label={group.label}>
                {group.items.map((item) => {
                  const Icon = item.icon;
                  const active = item.id === activeSection;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => onSelectSection(item.id)}
                      className={`group flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] transition-colors ${
                        active
                          ? "bg-mint-bg font-medium text-primary"
                          : "text-secondary hover:bg-surface-elevated hover:text-primary"
                      }`}
                    >
                      <Icon
                        className={`h-4 w-4 shrink-0 ${
                          active
                            ? "text-mint"
                            : "text-muted group-hover:text-secondary"
                        }`}
                        strokeWidth={1.75}
                      />
                      <span className="truncate">{item.label}</span>
                    </button>
                  );
                })}
              </nav>
            </div>
          ))}
        </div>
      </aside>

      {/* Scrollable Form Canvas */}
      <div className="flex-1 overflow-y-auto px-8 py-6">
        <div className="mx-auto max-w-3xl space-y-6">
          <div className="flex flex-wrap items-start justify-between gap-4 border-b border-border-subtle pb-4">
            <div>
              <h1 className="text-2xl font-semibold tracking-tight text-primary">
                {currentItem.label}
              </h1>
              <p className="mt-1 text-[13px] text-secondary">
                {currentItem.description}
              </p>
            </div>

            {activeSection === "models" && (
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  onClick={() => void onRefreshTelemetry()}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
                >
                  <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
                  Refresh
                </button>
                <button
                  type="button"
                  onClick={() => void handleOpenConfigFolder()}
                  disabled={!inTauri}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-surface px-3 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
                >
                  <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
                  Open config dir
                </button>
              </div>
            )}
          </div>

          {activeSection === "models" && (
            <div className="space-y-5">
              {/* Live Monthly Budget Progress Bars */}
              <section className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
                <div className="flex items-center justify-between gap-2">
                  <div>
                    <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                      Monthly Budget Guard
                    </div>
                    <p className="mt-0.5 text-xs text-secondary">
                      Auto-downgrades planning to primary at 75%, pauses
                      background jobs at 90%.
                    </p>
                  </div>
                  {budget[0]?.month && (
                    <StatusPill tone="neutral" label={`${budget[0].month} UTC`} />
                  )}
                </div>

                {budget.length > 0 ? (
                  <div className="space-y-4">
                    {budget.map((b) => (
                      <BudgetBar
                        key={b.provider}
                        provider={PROVIDER_DISPLAY[b.provider] ?? b.provider}
                        spentUsd={b.spentUsd}
                        capUsd={b.capUsd}
                        level={b.level}
                      />
                    ))}
                  </div>
                ) : (
                  <div className="space-y-4">
                    <BudgetBar provider="OpenAI" spentUsd={0} capUsd={40} />
                    <BudgetBar
                      provider="Google Gemini AI Studio"
                      spentUsd={0}
                      capUsd={10}
                    />
                  </div>
                )}
              </section>

              {/* Configured Providers */}
              <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-5">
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
                                Cap ${p.monthlyCapUsd.toFixed(0)}/mo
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
              </section>

              {/* Model Routing Tiers */}
              {providersStatus?.models && (
                <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-5">
                  <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                    Model Routing Tiers
                  </div>
                  <dl className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    {[
                      ["triage", providersStatus.models.triage],
                      ["primary", providersStatus.models.primary],
                      ["planning", providersStatus.models.planning],
                      ["multimodal", providersStatus.models.multimodal],
                      ["imageGen", providersStatus.models.imageGen],
                      ["fallback", providersStatus.models.fallback],
                      ["imageFallback", providersStatus.models.imageFallback],
                    ].map(([tier, model]) => (
                      <div
                        key={tier}
                        className="flex items-center justify-between gap-2 rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs"
                      >
                        <dt className="font-mono text-muted">{tier}</dt>
                        <dd className="truncate font-mono text-primary">
                          {model}
                        </dd>
                      </div>
                    ))}
                  </dl>
                </section>
              )}

              {/* XDG Plaintext Storage Status */}
              <section className="rounded-xl border border-border-subtle bg-surface p-5">
                <div className="flex flex-wrap items-start justify-between gap-3">
                  <div className="flex items-start gap-3">
                    <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-mint/30 bg-mint-bg text-mint">
                      <ShieldCheck className="h-4 w-4" strokeWidth={1.75} />
                    </div>
                    <div className="min-w-0">
                      <h2 className="text-sm font-medium text-primary">
                        Plaintext XDG Config & auth.json
                      </h2>
                      <p className="mt-1 text-[13px] text-secondary">
                        API keys are stored locally in{" "}
                        <code className="font-mono text-primary">
                          {providersStatus?.authPath ?? "~/.config/nexus/auth.json"}
                        </code>{" "}
                        with <code className="font-mono text-primary">0600</code>{" "}
                        permissions (precedence: Env &gt; auth.json &gt;
                        config.jsonc).
                      </p>
                      <p className="mt-1.5 truncate font-mono text-[11px] text-muted">
                        XDG Config Dir:{" "}
                        <span className="text-secondary">
                          {providersStatus?.configDir ?? "~/.config/nexus"}
                        </span>
                      </p>
                      <p className="mt-0.5 truncate font-mono text-[11px] text-muted">
                        Config:{" "}
                        {providersStatus?.configPath ??
                          "~/.config/nexus/config.jsonc"}
                      </p>
                    </div>
                  </div>

                  <StatusPill
                    tone={
                      providersStatus?.authPermissionsOk === false
                        ? "amber"
                        : "mint"
                    }
                    dot
                    label={
                      providersStatus?.authExists
                        ? providersStatus.authPermissionsOk
                          ? "auth.json · 0600 OK"
                          : "auth.json · Check perms"
                        : "Local-only"
                    }
                  />
                </div>
              </section>
            </div>
          )}

          {activeSection === "notifications" && <NotificationsSettingsPanel />}

          {activeSection === "plugins" && <PluginsSettingsPanel />}

          {activeSection === "storage" && (
            <div className="space-y-4">
              <div className="rounded-xl border border-border-subtle bg-surface p-5">
                <div className="flex flex-wrap items-start justify-between gap-4">
                  <div>
                    <h2 className="text-sm font-medium text-primary">
                      Local Data Directory
                    </h2>
                    <p className="mt-1.5 font-mono text-xs text-primary">
                      {providersStatus?.configDir ?? "~/.config/nexus"}
                    </p>
                    <p className="mt-2 text-[13px] text-secondary">
                      Holds{" "}
                      <code className="font-mono text-primary">config.jsonc</code>
                      , <code className="font-mono text-primary">auth.json</code>
                      , <code className="font-mono text-primary">brain/</code>,{" "}
                      <code className="font-mono text-primary">agents/</code>,{" "}
                      <code className="font-mono text-primary">artifacts/</code>
                      , and{" "}
                      <code className="font-mono text-primary">nexus.db</code>.
                    </p>
                  </div>

                  <button
                    type="button"
                    onClick={() => void handleOpenConfigFolder()}
                    disabled={!inTauri}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
                  >
                    <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
                    Open folder
                  </button>
                </div>
              </div>
            </div>
          )}

          {activeSection === "privacy" && (
            <div className="rounded-xl border border-border-subtle bg-surface p-5">
              <h2 className="text-sm font-medium text-primary">
                Governed Autonomy Policies
              </h2>
              <p className="mt-1 text-[13px] text-secondary">
                Every tool or external action resolves to one of three explicit
                tiers.
              </p>
              <div className="mt-4 flex flex-wrap gap-2">
                <PolicyBadge policy="allowed" />
                <PolicyBadge policy="ask" />
                <PolicyBadge policy="denied" />
              </div>
            </div>
          )}

          {activeSection === "about" && (
            <div className="rounded-xl border border-border-subtle bg-surface p-5">
              <div className="flex items-center justify-between gap-3">
                <div>
                  <h2 className="text-sm font-medium text-primary">NEXUS</h2>
                  <p className="mt-1 text-[13px] text-secondary">
                    Personal AI Operating System & Universal Agent Control Plane
                  </p>
                </div>
                <StatusPill
                  tone="mint"
                  label={`v${coreVersion ?? "0.1.0"}`}
                />
              </div>
              <dl className="mt-4 grid grid-cols-2 gap-3 border-t border-border-subtle pt-4 text-[13px]">
                <div>
                  <dt className="text-xs text-muted">Shell</dt>
                  <dd className="mt-0.5 text-primary">Tauri 2</dd>
                </div>
                <div>
                  <dt className="text-xs text-muted">Frontend</dt>
                  <dd className="mt-0.5 text-primary">
                    React + TypeScript + Tailwind CSS
                  </dd>
                </div>
                <div>
                  <dt className="text-xs text-muted">Core Backend</dt>
                  <dd className="mt-0.5 text-primary">
                    Rust (nexus-core) + Tokio
                  </dd>
                </div>
                <div>
                  <dt className="text-xs text-muted">License</dt>
                  <dd className="mt-0.5 text-primary">MIT · Local-First</dd>
                </div>
              </dl>
            </div>
          )}

          {activeSection !== "models" &&
            activeSection !== "notifications" &&
            activeSection !== "plugins" &&
            activeSection !== "storage" &&
            activeSection !== "privacy" &&
            activeSection !== "about" && (
              <div className="rounded-xl border border-border-subtle bg-surface p-5">
                <div className="flex items-center justify-between gap-3">
                  <h2 className="text-sm font-medium text-primary">
                    {currentItem.label} Configuration
                  </h2>
                  <StatusPill tone="neutral" label="Shell ready" />
                </div>
                <p className="mt-2 text-[13px] text-secondary">
                  Settings controls for {currentItem.label} will connect to{" "}
                  <code className="font-mono text-primary">nexus-core</code>{" "}
                  via Tauri IPC in upcoming milestones.
                </p>
              </div>
            )}
        </div>
      </div>
    </div>
  );
}
