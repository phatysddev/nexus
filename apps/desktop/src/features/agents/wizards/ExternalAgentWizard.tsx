import { Terminal } from "lucide-react";
import { Button, WizardLayout, WizardStepper } from "../../../components/ui";
import { ConfigurationStep } from "../components/external/ConfigurationStep";
import { ExternalPreview } from "../components/external/ExternalPreview";
import { IdentityStep } from "../components/external/IdentityStep";
import { RoutingMetadataFields } from "../components/RoutingMetadataFields";
import { TestActivateStep } from "../components/external/TestActivateStep";
import { ToolsTrustStep } from "../components/external/ToolsTrustStep";
import type { ExternalAgentWizardProps } from "../external";
import { useExternalAgentWizard } from "../hooks/useExternalAgentWizard";
import { WIZARD_STEPS } from "../wizardSteps";

export function ExternalAgentWizard(props: ExternalAgentWizardProps) {
  const { initialAgent, onCancel } = props;
  const model = useExternalAgentWizard(props);
  const {
    isEditing,
    step,
    setStep,
    validationResult,
    saving,
    error,
    slugValid,
    canContinue,
    persistAgent,
  } = model;

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-canvas">
      <div className="border-b border-border-subtle bg-sidebar px-6 py-3.5">
        <div className="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-mint/40 bg-mint-bg text-mint">
              <Terminal className="h-4 w-4" strokeWidth={1.75} />
            </div>
            <div>
              <h1 className="text-sm font-semibold text-primary">
                {isEditing
                  ? `Edit @${initialAgent?.name}`
                  : "Create External Agent (BYOA)"}
              </h1>
              <p className="text-[11px] text-muted">
                Codex · Claude Code · Antigravity with Isolated Workspaces
              </p>
            </div>
          </div>

          <WizardStepper steps={WIZARD_STEPS} currentStep={step} />
        </div>
      </div>

      <WizardLayout preview={<ExternalPreview model={model} />}>
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
            {error}
          </div>
        )}

        {step === 0 && <><IdentityStep model={model} /><RoutingMetadataFields form={model.routingMetadata} /></>}
        {step === 1 && <ConfigurationStep model={model} />}
        {step === 2 && <ToolsTrustStep model={model} />}
        {step === 3 && <TestActivateStep model={model} />}
      </WizardLayout>

      <div className="flex items-center justify-between border-t border-border-subtle bg-sidebar px-6 py-3.5">
        <button
          type="button"
          onClick={step === 0 ? onCancel : () => setStep((s) => s - 1)}
          className="rounded-lg border border-border-subtle bg-surface px-3.5 py-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
        >
          {step === 0 ? "Cancel" : "Back"}
        </button>

        <div className="flex items-center gap-2">
          <Button
            disabled={saving || !slugValid}
            onClick={() => void persistAgent(false)}
            variant="draft"
          >
            Save draft
          </Button>

          {step < WIZARD_STEPS.length - 1 ? (
            <button
              type="button"
              disabled={!canContinue}
              onClick={() => setStep((s) => s + 1)}
              className="rounded-lg bg-mint px-4 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              Continue
            </button>
          ) : (
            <Button
              disabled={saving || !validationResult?.passed}
              onClick={() => void persistAgent(true)}
              title={
                validationResult?.passed
                  ? "Save and activate external agent"
                  : "Run sandbox validation first to enable activation"
              }
              variant="primarySmall"
            >
              {saving ? "Activating…" : "Activate agent"}
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
