import { CheckCircle2 } from "lucide-react";
import { Button, StatusPill, WizardLayout, WizardStepper } from "../../../components/ui";
import { ConfigurationStep } from "../components/generative/ConfigurationStep";
import { IdentityStep } from "../components/generative/IdentityStep";
import { RoutingMetadataFields } from "../components/RoutingMetadataFields";
import { StylePreview } from "../components/generative/StylePreview";
import { TestStep } from "../components/generative/TestStep";
import { ToolsStep } from "../components/generative/ToolsStep";
import { type GenerativeAgentWizardProps } from "../generative";
import { useGenerativeAgentWizard } from "../hooks/useGenerativeAgentWizard";
import { WIZARD_STEPS } from "../wizardSteps";

export function GenerativeAgentWizard(props: GenerativeAgentWizardProps) {
  const model = useGenerativeAgentWizard(props);
  const {
    initialAgent, onCancel, isEditing, step,
    setStep, testResult, testAccepted,
    saving, setError, error, slugValid,
    handleSave,
  } = model;

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-canvas">
      {/* Top Horizontal Stepper Bar */}
      <div className="flex flex-wrap items-center justify-between gap-4 border-b border-border-subtle bg-sidebar/60 px-6 py-3.5">
        <div className="overflow-x-auto">
          <WizardStepper steps={WIZARD_STEPS} currentStep={step} />
        </div>
        <StatusPill
          tone="mint"
          label={isEditing ? `Editing @${initialAgent?.name}` : "Generative Agent"}
        />
      </div>

      {error && (
        <div className="flex items-center justify-between gap-3 border-b border-danger/30 bg-danger-bg px-6 py-2 text-xs text-danger">
          <span className="truncate">{error}</span>
          <Button
            onClick={() => setError(null)}
            variant="dismiss"
         >
            Dismiss
          </Button>
        </div>
      )}

      {/* Split Form + Sticky Preview / Permission Summary */}
      <WizardLayout preview={<StylePreview model={model} />}>
        {step === 0 && (
          <><IdentityStep model={model} /><RoutingMetadataFields form={model.routingMetadata} /></>
        )}

        {step === 1 && (
          <ConfigurationStep model={model} />
        )}

        {step === 2 && (
          <ToolsStep model={model} />
        )}

        {step === 3 && (
          <TestStep model={model} />
        )}
      </WizardLayout>

      {/* Sticky Bottom Footer */}
      <footer className="flex items-center justify-between gap-3 border-t border-border-subtle bg-sidebar px-6 py-3">
        <div className="flex items-center gap-2">
          <Button
            onClick={step === 0 ? onCancel : () => setStep((s) => s - 1)}
            disabled={saving}
            variant="draft"
         >
            {step === 0 ? "Cancel" : "Back"}
          </Button>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => void handleSave(false)}
            disabled={saving || !slugValid}
            className="rounded-lg border border-border-subtle bg-surface px-3.5 py-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50"
          >
            Save draft
          </button>

          {step < WIZARD_STEPS.length - 1 ? (
            <Button
              onClick={() => setStep((s) => s + 1)}
              disabled={!slugValid}
              variant="primarySmall"
           >
              Continue
            </Button>
          ) : (
            <button
              type="button"
              onClick={() => void handleSave(true)}
              disabled={
                saving ||
                !slugValid ||
                !testAccepted ||
                !testResult?.imageDataUrl
              }
              className="inline-flex items-center gap-1.5 rounded-lg bg-mint px-4 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-40"
            >
              <CheckCircle2 className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{saving ? "Saving…" : "Activate agent"}</span>
            </button>
          )}
        </div>
      </footer>
    </div>
  );
}
