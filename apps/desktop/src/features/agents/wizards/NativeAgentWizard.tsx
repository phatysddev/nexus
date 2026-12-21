import { Bot } from "lucide-react";
import { Button, WizardLayout, WizardStepper } from "../../../components/ui";
import { ConfigurationStep } from "../components/native/ConfigurationStep";
import { IdentityStep } from "../components/native/IdentityStep";
import { RoutingMetadataFields } from "../components/RoutingMetadataFields";
import { PermissionSummary } from "../components/native/PermissionSummary";
import { TestStep } from "../components/native/TestStep";
import { ToolsStep } from "../components/native/ToolsStep";
import { useNativeAgentWizard } from "../hooks/useNativeAgentWizard";
import { type NativeAgentWizardProps } from "../native";
import { WIZARD_STEPS } from "../wizardSteps";

export function NativeAgentWizard(props: NativeAgentWizardProps) {
  const model = useNativeAgentWizard(props);
  const {
    initialAgent, onCancel, isEditing, step,
    setStep, testResult, saving,
    error, slugValid, canContinue, persistAgent,
  } = model;

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-canvas">
      {/* Top Stepper */}
      <div className="border-b border-border-subtle bg-sidebar px-6 py-3.5">
        <div className="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-mint/40 bg-mint-bg text-mint">
              <Bot className="h-4 w-4" strokeWidth={1.75} />
            </div>
            <div>
              <h1 className="text-sm font-semibold text-primary">
                {isEditing ? `Edit @${initialAgent?.name}` : "Create Native Agent"}
              </h1>
              <p className="text-[11px] text-muted">
                Smart Routing + Governed MCP Tool Execution
              </p>
            </div>
          </div>

          <WizardStepper steps={WIZARD_STEPS} currentStep={step} />
        </div>
      </div>

      {/* Main Content + Sticky Preview */}
      <WizardLayout preview={<PermissionSummary model={model} />}>
        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
            {error}
          </div>
        )}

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

      {/* Sticky Footer */}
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
              disabled={saving || !testResult?.passed}
              onClick={() => void persistAgent(true)}
              title={
                testResult?.passed
                  ? "Save and activate agent"
                  : "Run synthetic test first to enable activation"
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
