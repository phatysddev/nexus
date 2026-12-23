import { StatusDot, Switch } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";
import { SettingsGroup, SettingsRow } from "./SettingsPrimitives";

export function PrivacyRoutingCard({ model }: { model: SettingsModel }) {
  const { providersStatus, savingRouting, handleUpdatePrivacyRouting } = model;
  const privacy = providersStatus?.privacy ?? {
    cloudModelUsage: true,
    localOnlyRequests: false,
  };
  const localOnlyEnforced =
    privacy.localOnlyRequests || !privacy.cloudModelUsage;

  return (
    <SettingsGroup
      title="Cloud & local privacy"
      action={
        <span
          className={`inline-flex items-center gap-1.5 text-xs ${
            localOnlyEnforced ? "text-mint" : "text-muted"
          }`}
        >
          <StatusDot tone={localOnlyEnforced ? "mint" : "muted"} />
          <span>{localOnlyEnforced ? "Local-only" : "Cloud + Local"}</span>
        </span>
      }
    >
      <SettingsRow
        label="Cloud model usage"
        description="Allow OpenAI, Google Gemini, and Anthropic API requests when not overridden by Local-only mode."
        control={
          <Switch
            checked={privacy.cloudModelUsage}
            disabled={savingRouting}
            label="Cloud model usage"
            hideLabel
            onChange={(next) =>
              void handleUpdatePrivacyRouting({ cloudModelUsage: next })
            }
          />
        }
      />

      <SettingsRow
        label="Local-only requests"
        description="Block outbound cloud model calls and route strictly to local Ollama. Remote workers require loopback unless explicitly allowlisted."
        control={
          <Switch
            checked={privacy.localOnlyRequests}
            disabled={savingRouting}
            label="Local-only requests"
            hideLabel
            onChange={(next) =>
              void handleUpdatePrivacyRouting({ localOnlyRequests: next })
            }
          />
        }
      />

      {localOnlyEnforced && (
        <p className="py-2.5 text-xs text-muted">
          Local-only policy active. Requests route exclusively to{" "}
          <code className="font-mono text-mint">
            {providersStatus?.routing?.localInference ?? "the selected Ollama model"}
          </code>{" "}
          and fail closed if unreachable.
        </p>
      )}
    </SettingsGroup>
  );
}
