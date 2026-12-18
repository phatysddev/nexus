import { Card } from "../../../../components/ui";
import { type GenerativeAgentWizardModel } from "../../hooks/useGenerativeAgentWizard";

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

        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
          <label className="block space-y-1.5">
            <span className="text-xs font-medium text-secondary">
              Output Type
            </span>
            <select
              value={outputType}
              onChange={(e) => setOutputType(e.target.value)}
              className={inputClass}
            >
              <option value="Image Generation">Image Generation</option>
              <option value="Asset Variants">Asset Variants</option>
            </select>
          </label>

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
        </div>

        <label className="block space-y-1.5">
          <span className="text-xs font-medium text-secondary">
            Routing Example Prompt
          </span>
          <input
            type="text"
            value={routingExample}
            onChange={(e) => setRoutingExample(e.target.value)}
            className={inputClass}
          />
        </label>
      </Card>
    </>
  );
}
