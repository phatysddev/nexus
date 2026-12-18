import { Terminal } from "lucide-react";
import { Card, StatusPill } from "../../../../components/ui";
import { EXTERNAL_ADAPTERS } from "../../external";
import { type ExternalAgentWizardModel } from "../../hooks/useExternalAgentWizard";

export function IdentityStep({ model }: { model: ExternalAgentWizardModel }) {
  const {
    isEditing,
    adapter,
    selectAdapter,
    name,
    setName,
    slugValid,
    category,
    setCategory,
    description,
    setDescription,
    capabilitiesInput,
    setCapabilitiesInput,
  } = model;

  return (
    <Card variant="form">
      <div>
        <h2 className="text-base font-semibold text-primary">
          1. External Adapter &amp; Identity
        </h2>
        <p className="mt-0.5 text-xs text-secondary">
          Select which external coding agent CLI or bridge NEXUS orchestrates.
        </p>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        {EXTERNAL_ADAPTERS.map((item) => {
          const active = adapter === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => selectAdapter(item.id)}
              className={`flex flex-col justify-between rounded-xl border p-3.5 text-left transition-colors ${
                active
                  ? "border-mint/50 bg-mint-bg/40"
                  : "border-border-subtle bg-canvas hover:border-border-strong"
              }`}
            >
              <div>
                <div className="flex items-center justify-between gap-2">
                  <Terminal
                    className={`h-4 w-4 ${active ? "text-mint" : "text-muted"}`}
                    strokeWidth={1.75}
                  />
                  <StatusPill
                    tone={active ? "mint" : "neutral"}
                    label={item.binaryHint}
                    dot={false}
                  />
                </div>
                <div className="mt-2.5 text-xs font-semibold text-primary">
                  {item.name}
                </div>
                <p className="mt-1 text-[11px] leading-relaxed text-secondary">
                  {item.tagline}
                </p>
              </div>
            </button>
          );
        })}
      </div>

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
        <div>
          <label className="block text-xs font-medium text-secondary">
            Agent Slug (`~/.config/nexus/agents/&lt;slug&gt;.md`)
          </label>
          <input
            type="text"
            value={name}
            disabled={isEditing}
            onChange={(e) => setName(e.target.value)}
            placeholder="sec-audit-codex"
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary disabled:opacity-60 focus:border-border-strong focus:outline-none"
          />
          {!slugValid && (
            <p className="mt-1 text-[11px] text-danger">
              Use lowercase letters, digits, and `-` only.
            </p>
          )}
        </div>

        <div>
          <label className="block text-xs font-medium text-secondary">
            Category
          </label>
          <input
            type="text"
            value={category}
            onChange={(e) => setCategory(e.target.value)}
            placeholder="Security Audit"
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
          />
        </div>
      </div>

      <div>
        <label className="block text-xs font-medium text-secondary">
          Description
        </label>
        <textarea
          rows={2}
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
        />
      </div>

      <div>
        <label className="block text-xs font-medium text-secondary">
          Capabilities (comma-separated)
        </label>
        <input
          type="text"
          value={capabilitiesInput}
          onChange={(e) => setCapabilitiesInput(e.target.value)}
          placeholder="static-analysis, owasp-check, read-only-audit"
          className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
        />
      </div>
    </Card>
  );
}
