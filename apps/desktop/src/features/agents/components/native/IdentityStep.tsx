import { Card } from "../../../../components/ui";
import { type NativeAgentWizardModel } from "../../hooks/useNativeAgentWizard";

export function IdentityStep({ model }: { model: NativeAgentWizardModel }) {
  const {
    isEditing, name, setName, category,
    setCategory, description, setDescription, capabilities,
    setCapabilities, routingExample, setRoutingExample, setTestPrompt,
    slugValid,
  } = model;
  return (
    <Card variant="form">
      <div>
        <h2 className="text-base font-semibold text-primary">
          1. Agent Identity
        </h2>
        <p className="mt-0.5 text-xs text-secondary">
          Stored as{" "}
          <code className="font-mono text-primary">
            ~/.config/nexus/agents/{name || "agent"}.md
          </code>
        </p>
      </div>

      <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
        <div>
          <label className="block text-xs font-medium text-secondary">
            Agent ID (filename slug)
          </label>
          <input
            type="text"
            value={name}
            disabled={isEditing}
            onChange={(e) => setName(e.target.value)}
            placeholder="my-subscription"
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-[13px] text-primary focus:border-border-strong focus:outline-none disabled:opacity-60"
          />
          {!slugValid && (
            <p className="mt-1 text-[11px] text-danger">
              Use lowercase letters, digits, and hyphens only.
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
            placeholder="Personal Finance"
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
          value={capabilities}
          onChange={(e) => setCapabilities(e.target.value)}
          className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
        />
      </div>

      <div>
        <label className="block text-xs font-medium text-secondary">
          Routing Examples (one per line)
        </label>
        <textarea
          rows={2}
          value={routingExample}
          onChange={(e) => {
            setRoutingExample(e.target.value);
            setTestPrompt(e.target.value.split("\n")[0] ?? "");
          }}
          className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
        />
      </div>
    </Card>
  );
}
