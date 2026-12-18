import {
  findSettingsItem,
  SETTINGS_GROUPS,
  type SettingsSection,
} from "../routes";
import { BudgetBar, PolicyBadge, StatusPill } from "../components/ui";

interface SettingsViewProps {
  activeSection: SettingsSection;
  onSelectSection: (section: SettingsSection) => void;
  coreVersion?: string | null;
}

export function SettingsView({
  activeSection,
  onSelectSection,
  coreVersion,
}: SettingsViewProps) {
  const currentItem = findSettingsItem(activeSection);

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
          <div className="border-b border-border-subtle pb-4">
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              {currentItem.label}
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              {currentItem.description}
            </p>
          </div>

          {activeSection === "models" && (
            <div className="space-y-4">
              <div className="rounded-xl border border-border-subtle bg-surface p-5">
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <h2 className="text-sm font-medium text-primary">
                      Plaintext XDG Credentials
                    </h2>
                    <p className="mt-1 text-[13px] text-secondary">
                      API keys are stored locally in{" "}
                      <code className="font-mono text-primary">
                        ~/.config/nexus/auth.json
                      </code>{" "}
                      with <code className="font-mono text-primary">0600</code>{" "}
                      permissions or resolved via{" "}
                      <code className="font-mono text-primary">
                        {"{env:VAR_NAME}"}
                      </code>
                      .
                    </p>
                  </div>
                  <StatusPill tone="mint" label="Local-only" />
                </div>
              </div>

              <div className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
                <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                  Monthly Budget Caps
                </div>
                <BudgetBar provider="OpenAI" spentUsd={0} capUsd={40} />
                <BudgetBar
                  provider="Google Gemini AI Studio"
                  spentUsd={0}
                  capUsd={10}
                />
              </div>
            </div>
          )}

          {activeSection === "storage" && (
            <div className="space-y-4">
              <div className="rounded-xl border border-border-subtle bg-surface p-5">
                <h2 className="text-sm font-medium text-primary">
                  Local Data Directory
                </h2>
                <p className="mt-1.5 font-mono text-xs text-secondary">
                  ~/.config/nexus/ (macOS/Ubuntu) · %APPDATA%\nexus\ (Windows)
                </p>
                <p className="mt-2 text-[13px] text-secondary">
                  Holds <code className="font-mono text-primary">config.jsonc</code>
                  , <code className="font-mono text-primary">auth.json</code>,{" "}
                  <code className="font-mono text-primary">brain/</code>,{" "}
                  <code className="font-mono text-primary">agents/</code>,{" "}
                  <code className="font-mono text-primary">artifacts/</code>,
                  and <code className="font-mono text-primary">nexus.db</code>.
                </p>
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
