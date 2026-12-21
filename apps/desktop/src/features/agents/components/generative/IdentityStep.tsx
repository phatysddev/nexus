import { Grid2x2, Sparkles } from "lucide-react";
import { Card } from "../../../../components/ui";
import { type GenerativeAgentWizardModel } from "../../hooks/useGenerativeAgentWizard";

const OUTPUT_TYPE_CARDS = [
  {
    id: "Image Generation",
    hint: "Prompt-enhanced single sprites or illustrations.",
    Icon: Sparkles,
  },
  {
    id: "Asset Variants",
    hint: "Multi-variant sheets guided by local reference images.",
    Icon: Grid2x2,
  },
] as const;

export function IdentityStep({ model }: { model: GenerativeAgentWizardModel }) {
  const {
    isEditing, name, setName, category,
    setCategory, description, setDescription, outputType,
    setOutputType, capabilities, setCapabilities, routingExample,
    setRoutingExample, inputClass,
  } = model;
  return (
    <>
      <div>
        <h1 className="text-2xl font-semibold tracking-tight text-primary">
          1. Identity
        </h1>
        <p className="mt-1 text-[13px] text-secondary">
          Define the generative agent name, output format, and routing
          hints.
        </p>
      </div>

      <Card variant="form">
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <label className="block space-y-1.5">
            <span className="text-xs font-medium text-secondary">
              Agent ID (slug)
            </span>
            <input
              type="text"
              value={name}
              disabled={isEditing}
              onChange={(e) => setName(e.target.value)}
              placeholder="pixel-gen-style"
              className={`${inputClass} font-mono disabled:opacity-60`}
            />
          </label>

          <label className="block space-y-1.5">
            <span className="text-xs font-medium text-secondary">
              Category
            </span>
            <input
              type="text"
              value={category}
              onChange={(e) => setCategory(e.target.value)}
              className={inputClass}
            />
          </label>
        </div>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-secondary">
            Description
          </span>
          <textarea
            rows={2}
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            className={inputClass}
          />
        </label>

        <div className="space-y-1.5">
          <span className="text-xs font-medium text-secondary">
            Output Type
          </span>
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            {OUTPUT_TYPE_CARDS.map(({ id, hint, Icon }) => {
              const active = outputType === id || (id === "Asset Variants" && outputType === "asset_variants");
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => setOutputType(id)}
                  className={`rounded-xl border p-3 text-left transition-colors ${
                    active
                      ? "border-mint/50 bg-mint-bg/40"
                      : "border-border-subtle bg-canvas hover:border-border-strong"
                  }`}
                >
                  <div className="flex items-center gap-2 text-xs font-semibold text-primary">
                    <Icon
                      className={`h-4 w-4 ${active ? "text-mint" : "text-muted"}`}
                      strokeWidth={1.75}
                    />
                    <span>{id}</span>
                  </div>
                  <p className="mt-1 text-[11px] text-secondary">{hint}</p>
                </button>
              );
            })}
          </div>
        </div>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-secondary">
            Capabilities Tags
          </span>
          <input
            type="text"
            value={capabilities}
            onChange={(e) => setCapabilities(e.target.value)}
            className={inputClass}
          />
        </label>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-secondary">
            Routing Examples (one per line)
          </span>
          <textarea
            rows={2}
            value={routingExample}
            onChange={(e) => setRoutingExample(e.target.value)}
            className={inputClass}
          />
        </label>
      </Card>
    </>
  );
}
