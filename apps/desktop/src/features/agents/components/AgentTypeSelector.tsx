import { Bot, ImageIcon, Terminal } from "lucide-react";
import { Button, StatusPill } from "../../../components/ui";
import { type AgentsModel } from "../hooks/useAgents";

export function AgentTypeSelector({ model }: { model: AgentsModel }) {
  const { onWizardModeChange, setWizardMode, closeWizard } = model;
  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto bg-canvas px-6 py-8">
      <div className="mx-auto w-full max-w-4xl space-y-6">
        <div className="flex items-center justify-between border-b border-border-subtle pb-4">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight text-primary">
              Choose Agent Archetype
            </h1>
            <p className="mt-1 text-[13px] text-secondary">
              Select how this agent operates inside NEXUS.
            </p>
          </div>
          <button
            type="button"
            onClick={closeWizard}
            className="rounded-lg border border-border-subtle bg-surface px-3.5 py-2 text-xs font-medium text-secondary hover:border-border-strong hover:text-primary"
          >
            Cancel
          </button>
        </div>

        <div className="grid grid-cols-1 gap-4 md:grid-cols-3">
          <Button
            onClick={() => {
              setWizardMode({ kind: "native", agent: null });
              onWizardModeChange("Create native agent");
            }}
            variant="choiceCard"
         >
            <div>
              <div className="flex items-center justify-between">
                <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-mint/40 bg-mint-bg text-mint">
                  <Bot className="h-5 w-5" strokeWidth={1.75} />
                </div>
                <StatusPill tone="mint" label="Milestone 2" />
              </div>
              <h2 className="mt-4 text-base font-semibold text-primary">
                Native Agent
              </h2>
              <p className="mt-1.5 text-[13px] leading-relaxed text-secondary">
                Powered by Smart Routing models, Personal Brain context, and
                governed MCP tools like Gmail &amp; Google Sheets.
              </p>
            </div>
            <div className="mt-4 font-mono text-[11px] text-mint">
              e.g., My Subscription →
            </div>
          </Button>

          <Button
            onClick={() => {
              setWizardMode({ kind: "generative", agent: null });
              onWizardModeChange("Create generative agent");
            }}
            variant="choiceCard"
         >
            <div>
              <div className="flex items-center justify-between">
                <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-border-strong bg-canvas text-mint">
                  <ImageIcon className="h-5 w-5" strokeWidth={1.75} />
                </div>
                <StatusPill tone="mint" label="Active" />
              </div>
              <h2 className="mt-4 text-base font-semibold text-primary">
                Generative Agent
              </h2>
              <p className="mt-1.5 text-[13px] leading-relaxed text-secondary">
                Dedicated creative pipeline with locked style prompts, Art
                Bible references, and image model generation.
              </p>
            </div>
            <div className="mt-4 font-mono text-[11px] text-mint">
              e.g., Pixel Gen Style →
            </div>
          </Button>

          <Button
            onClick={() => {
              setWizardMode({ kind: "external", agent: null });
              onWizardModeChange("Create external agent");
            }}
            variant="choiceCard"
          >
            <div>
              <div className="flex items-center justify-between">
                <div className="flex h-10 w-10 items-center justify-center rounded-lg border border-mint/40 bg-mint-bg text-mint">
                  <Terminal className="h-5 w-5" strokeWidth={1.75} />
                </div>
                <StatusPill tone="mint" label="Milestone 3" />
              </div>
              <h2 className="mt-4 text-base font-semibold text-primary">
                External Agent (BYOA)
              </h2>
              <p className="mt-1.5 text-[13px] leading-relaxed text-secondary">
                Orchestrate Codex, Claude Code, or Antigravity via local CLI
                adapters and isolated read-only or worktree sandboxes.
              </p>
            </div>
            <div className="mt-4 font-mono text-[11px] text-mint">
              e.g., Security Audit →
            </div>
          </Button>
        </div>
      </div>
    </div>
  );
}
