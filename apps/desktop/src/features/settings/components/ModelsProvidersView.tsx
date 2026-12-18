import { ShieldCheck } from "lucide-react";
import { BudgetBar, Card, StatusPill } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";
import { PROVIDER_DISPLAY } from "../settings";
import { ProviderList } from "./ProviderList";

export function ModelsProvidersView({ model }: { model: SettingsModel }) {
  const { budget, providersStatus } = model;
  return (
    <div className="space-y-5">
      {/* Live Monthly Budget Progress Bars */}
      <Card as="section" variant="form">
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
      </Card>

      {/* Configured Providers */}
      <ProviderList model={model} />

      {/* Model Routing Tiers */}
      {providersStatus?.models && (
        <Card as="section" variant="compact">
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
        </Card>
      )}

      {/* XDG Plaintext Storage Status */}
      <Card as="section">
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
      </Card>
    </div>
  );
}
