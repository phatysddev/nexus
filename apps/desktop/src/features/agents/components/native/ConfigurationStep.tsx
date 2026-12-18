import { Card, ToggleSwitch } from "../../../../components/ui";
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
        <div>
          <label className="block text-xs font-medium text-secondary">
            Provider
          </label>
          <select
            value={provider}
            onChange={(e) => handleProviderChange(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
          >
            <option value="openai">OpenAI</option>
            <option value="gemini">Google Gemini</option>
          </select>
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
          className="mt-2 w-full accent-emerald-400"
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
        <div>
          <label className="block text-xs font-medium text-secondary">
            Preferred Currency
          </label>
          <select
            value={preferredCurrency}
            onChange={(e) => setPreferredCurrency(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
          >
            <option value="THB">THB (Thai Baht)</option>
            <option value="USD">USD (US Dollar)</option>
            <option value="EUR">EUR (Euro)</option>
          </select>
        </div>

        <div>
          <label className="block text-xs font-medium text-secondary">
            Output Format
          </label>
          <select
            value={outputFormat}
            onChange={(e) => setOutputFormat(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
          >
            <option value="Structured summary">
              Structured summary
            </option>
            <option value="Executive brief">Executive brief</option>
            <option value="JSON report">JSON report</option>
          </select>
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
