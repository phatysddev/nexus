import { ShieldCheck, X } from "lucide-react";
import { useState } from "react";
import { Button } from "../../../components/ui";
import { starterTemplates, type AgentTemplate } from "../templates";
import { AgentIcon, TemplateCapabilityIcon } from "./AgentIcon";
import { archetypeLabels, chipClass } from "./AgentIdentity";
import { AgentOverlay } from "./AgentOverlay";

export function AgentTemplates({ onUseTemplate }: { onUseTemplate: (template: AgentTemplate) => void }) {
  const [preview, setPreview] = useState<AgentTemplate | null>(null);
  return (
    <section aria-labelledby="agent-templates-title" className="mt-10 border-t border-border-subtle pt-6">
      <header className="mb-4 flex flex-wrap items-center gap-x-3 gap-y-1.5">
        <h2 id="agent-templates-title" className="text-base font-semibold tracking-tight text-primary">Templates</h2>
        <span className="rounded-full bg-surface-recessed px-2 py-0.5 text-[11px] text-secondary">
          Starter pack · Marketplace coming soon
        </span>
      </header>
      <ul className="agents-catalog-grid grid gap-4">
        {starterTemplates.map((template) => (
          <li key={template.id} className="agents-catalog-card relative min-h-[140px] min-w-0 p-5">
            <div className="flex items-center justify-between gap-2">
              <AgentIcon archetype={template.archetype} icon={template.icon} compact />
              <span className="flex items-center gap-2 text-muted">
                {template.capabilityIcons.map((name) => <TemplateCapabilityIcon key={name} name={name} />)}
              </span>
            </div>
            <h3 className="mt-4 text-sm font-semibold text-primary">
              <button type="button" aria-haspopup="dialog" onClick={() => setPreview(template)}
                className="cursor-pointer text-left after:absolute after:inset-0 after:rounded-xl focus-visible:after:outline-2 focus-visible:after:outline-mint">
                {template.name}
              </button>
            </h3>
            <p className="mt-1 line-clamp-2 text-[13px] leading-relaxed text-secondary" title={template.description}>
              {template.description}
            </p>
          </li>
        ))}
      </ul>
      {preview && <TemplatePreview template={preview} onClose={() => setPreview(null)} onUse={() => onUseTemplate(preview)} />}
    </section>
  );
}

function TemplatePreview({ template, onClose, onUse }: {
  template: AgentTemplate;
  onClose: () => void;
  onUse: () => void;
}) {
  return (
    <AgentOverlay variant="preview" label={`Template preview for ${template.name}`} onClose={onClose}>
      <div className="agents-overlay-panel max-h-full w-[420px] max-w-full overflow-y-auto rounded-xl border border-border-strong p-5">
        <header className="flex items-start gap-3">
          <AgentIcon archetype={template.archetype} icon={template.icon} />
          <div className="min-w-0 flex-1">
            <p className="text-xs text-secondary">{archetypeLabels[template.archetype]} · {template.category}</p>
            <h3 className="mt-0.5 text-base font-semibold tracking-tight text-primary">{template.name}</h3>
          </div>
          <Button variant="secondary" aria-label="Close template preview" onClick={onClose}>
            <X className="size-4" strokeWidth={1.75} />
          </Button>
        </header>
        <p className="mt-4 text-[13px] leading-relaxed text-secondary">{template.description}</p>
        <dl className="mt-4 grid gap-3">
          <TemplateMetadata title="Capabilities" items={template.preset.capabilities} />
          <TemplateMetadata title="Routing tags" items={template.preset.routingTags} />
          {template.preset.suggestedTools?.length ? (
            <TemplateMetadata title="Suggested tools" items={template.preset.suggestedTools} />
          ) : null}
        </dl>
        <p className="mt-4 flex items-center gap-2 rounded-lg bg-surface-recessed p-2.5 text-xs text-secondary">
          <ShieldCheck className="size-4 shrink-0 text-mint" strokeWidth={1.75} /> {template.safetyPosture}
        </p>
        <footer className="mt-4 flex justify-end">
          <Button variant="primary" onClick={onUse}>Use template</Button>
        </footer>
      </div>
    </AgentOverlay>
  );
}

function TemplateMetadata({ title, items }: { title: string; items: string[] }) {
  return (
    <div>
      <dt className="mb-1.5 text-xs font-medium text-primary">{title}</dt>
      <dd className="flex flex-wrap gap-1.5">
        {items.map((item) => <span className={chipClass} key={item}>{item}</span>)}
      </dd>
    </div>
  );
}
