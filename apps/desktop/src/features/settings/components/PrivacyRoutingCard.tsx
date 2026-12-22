import { Lock, ShieldAlert } from "lucide-react";
import { Card, StatusPill, ToggleSwitch } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";

export function PrivacyRoutingCard({ model }: { model: SettingsModel }) {
  const { providersStatus, savingRouting, handleUpdatePrivacyRouting } = model;
  const privacy = providersStatus?.privacy ?? {
    cloudModelUsage: true,
    localOnlyRequests: false,
  };
  const localOnlyEnforced =
    privacy.localOnlyRequests || !privacy.cloudModelUsage;

  return (
    <Card as="section" variant="form">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Privacy
          </div>
          <p className="mt-0.5 text-xs text-secondary">
            Control outbound cloud calls and enforce strictly local Ollama
            inference across Chat and Native Agents.
          </p>
        </div>
        <StatusPill
          tone={localOnlyEnforced ? "mint" : "neutral"}
          dot={localOnlyEnforced}
          label={localOnlyEnforced ? "Local-only Active" : "Cloud + Local"}
        />
      </div>

      <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
        <div className="flex items-center justify-between gap-4 px-4 py-3.5">
          <div className="min-w-0">
            <div className="text-[13px] font-medium text-primary">
              Cloud model usage
            </div>
            <p className="mt-0.5 text-xs text-secondary">
              Allow OpenAI, Google Gemini, and Anthropic API requests when not
              overridden by Local-only mode.
            </p>
          </div>
          <ToggleSwitch
            checked={privacy.cloudModelUsage}
            disabled={savingRouting}
            onChange={(next) =>
              void handleUpdatePrivacyRouting({ cloudModelUsage: next })
            }
            label="Cloud model usage"
            className="[&>span:last-child]:sr-only"
          />
        </div>

        <div className="flex items-center justify-between gap-4 px-4 py-3.5">
          <div className="min-w-0">
            <div className="flex items-center gap-1.5 text-[13px] font-medium text-primary">
              <Lock className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
              <span>Local-only requests</span>
            </div>
            <p className="mt-0.5 text-xs text-secondary">
              Strictly block all outbound calls to OpenAI, Gemini, and Anthropic
              and route exclusively to local Ollama (never silently falls back
              to cloud). Remote workers require loopback unless you explicitly allow a private LAN IP.
            </p>
          </div>
          <ToggleSwitch
            checked={privacy.localOnlyRequests}
            disabled={savingRouting}
            onChange={(next) =>
              void handleUpdatePrivacyRouting({ localOnlyRequests: next })
            }
            label="Local-only requests"
            className="[&>span:last-child]:sr-only"
          />
        </div>
      </div>

      {localOnlyEnforced && (
        <div className="flex items-start gap-2.5 rounded-lg border border-mint/30 bg-mint-bg px-3.5 py-2.5 text-xs text-primary">
          <ShieldAlert
            className="mt-0.5 h-4 w-4 shrink-0 text-mint"
            strokeWidth={1.75}
          />
          <span>
            Enforced Local-Only Policy is active. All chat and native agent
            requests route exclusively to{" "}
            <code className="font-mono text-mint">
              {providersStatus?.routing?.localInference ?? "an Ollama model selected in Default Models"}
            </code>{" "}
            and fail closed if Ollama is unreachable.
          </span>
        </div>
      )}
    </Card>
  );
}
