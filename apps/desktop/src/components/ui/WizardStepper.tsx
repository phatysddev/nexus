import { Check } from "lucide-react";

export interface WizardStep {
  id: string;
  label: string;
}

interface WizardStepperProps {
  steps: WizardStep[];
  currentStep: number;
  className?: string;
}

export function WizardStepper({
  steps,
  currentStep,
  className = "",
}: WizardStepperProps) {
  return (
    <nav
      aria-label="Wizard progress"
      className={`flex items-center gap-2 ${className}`}
    >
      {steps.map((step, index) => {
        const isCompleted = index < currentStep;
        const isActive = index === currentStep;

        return (
          <div key={step.id} className="flex items-center gap-2">
            <div className="flex items-center gap-2">
              <span
                className={`flex h-6 w-6 items-center justify-center rounded-full border text-[11px] font-semibold transition-colors ${
                  isCompleted
                    ? "border-mint bg-mint text-mint-text"
                    : isActive
                      ? "border-mint bg-mint-bg text-mint"
                      : "border-border-strong bg-surface text-muted"
                }`}
              >
                {isCompleted ? (
                  <Check className="h-3.5 w-3.5" strokeWidth={1.75} />
                ) : (
                  index + 1
                )}
              </span>
              <span
                className={`text-[13px] whitespace-nowrap ${
                  isActive
                    ? "font-medium text-primary"
                    : isCompleted
                      ? "text-secondary"
                      : "text-muted"
                }`}
              >
                {step.label}
              </span>
            </div>

            {index < steps.length - 1 && (
              <div
                className={`mx-1 h-px w-8 ${
                  isCompleted ? "bg-mint/60" : "bg-border-subtle"
                }`}
              />
            )}
          </div>
        );
      })}
    </nav>
  );
}
