import { Card, Select, ToggleSwitch } from "../../../../components/ui";
import { type NativeAgentWizardModel } from "../../hooks/useNativeAgentWizard";

export function ConfigurationStep({ model }: { model: NativeAgentWizardModel }) {
  const {
    provider, primaryModel, setPrimaryModel,
    triageModel, setTriageModel, temperature, setTemperature,
    systemPrompt, setSystemPrompt, preferredCurrency, setPreferredCurrency,
    outputFormat, setOutputFormat, includeSourceRefs, setIncludeSourceRefs,
    reportUncertainty, setReportUncertainty, handleProviderChange,
  } = model;
  return (
    <Card variant="form">
      <div>
        <h2 className="text-base font-semibold text-primary">
          2. Model &amp; Response Configuration
        </h2>
        <p className="mt-0.5 text-xs text-secondary">
          Uses Smart Routing: a low-cost triage model filters receipts,
          and your primary model synthesizes structured summaries.
        </p>
      </div>

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
        <div className="space-y-1.5">
          <label className="block text-xs font-medium text-secondary">
            Provider
          </label>
          <Select
            ariaLabel="Provider"
            value={provider}
            onChange={handleProviderChange}
            options={[
              { value: "openai", label: "OpenAI" },
              { value: "gemini", label: "Google Gemini" },
            ]}
          />
        </div>

        <div>
          <label className="block text-xs font-medium text-secondary">
            Primary Synthesis Model
          </label>
          <input
            type="text"
            value={primaryModel}
            onChange={(e) => setPrimaryModel(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
          />
        </div>

        <div>
          <label className="block text-xs font-medium text-secondary">
            Triage Filter Model
          </label>
          <input
            type="text"
            value={triageModel}
            onChange={(e) => setTriageModel(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
          />
        </div>
      </div>

      <div>
        <div className="flex items-center justify-between text-xs">
          <label className="font-medium text-secondary">
            Temperature
          </label>
          <span className="font-mono text-mint">
            {temperature.toFixed(2)}
          </span>
        </div>
        <input
          type="range"
          min="0"
          max="1"
          step="0.05"
          value={temperature}
          onChange={(e) =>
            setTemperature(Number.parseFloat(e.target.value))
          }
          className="mt-2 w-full accent-[var(--accent-mint)]"
        />
      </div>

      <div>
        <label className="block text-xs font-medium text-secondary">
          System Prompt
        </label>
        <textarea
          rows={6}
          value={systemPrompt}
          onChange={(e) => setSystemPrompt(e.target.value)}
          className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs leading-relaxed text-primary focus:border-border-strong focus:outline-none"
        />
      </div>

      <div className="grid grid-cols-1 gap-4 border-t border-border-subtle pt-4 sm:grid-cols-2">
        <div className="space-y-1.5">
          <label className="block text-xs font-medium text-secondary">
            Preferred Currency
          </label>
          <Select
            ariaLabel="Preferred Currency"
            value={preferredCurrency}
            onChange={setPreferredCurrency}
            options={[
              { value: "THB", label: "THB (Thai Baht)" },
              { value: "USD", label: "USD (US Dollar)" },
              { value: "EUR", label: "EUR (Euro)" },
            ]}
          />
        </div>

        <div className="space-y-1.5">
          <label className="block text-xs font-medium text-secondary">
            Output Format
          </label>
          <Select
            ariaLabel="Output Format"
            value={outputFormat}
            onChange={setOutputFormat}
            options={[
              { value: "Structured summary", label: "Structured summary" },
              { value: "Executive brief", label: "Executive brief" },
              { value: "JSON report", label: "JSON report" },
            ]}
          />
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
          <span className="text-xs text-primary">
            Include source references
          </span>
          <ToggleSwitch
            checked={includeSourceRefs}
            onChange={setIncludeSourceRefs}
          />
        </div>
        <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
          <span className="text-xs text-primary">
            Report uncertainty
          </span>
          <ToggleSwitch
            checked={reportUncertainty}
            onChange={setReportUncertainty}
          />
        </div>
      </div>
    </Card>
  );
}
