import { Card, Checkbox, PolicyBadge, Select } from "../../../../components/ui";
import type { ToolPermission } from "../../../../types";
import { type GenerativeAgentWizardModel } from "../../hooks/useGenerativeAgentWizard";

export function ToolsStep({ model }: { model: GenerativeAgentWizardModel }) {
  const {
    memories, imageModel, outputDestination, setOutputDestination,
    refImagePolicy, setRefImagePolicy, referenceTransferPolicy,
    setReferenceTransferPolicy, selectedBrain, genBudgetCap,
    setGenBudgetCap, defaultDestination, toggleBrainDoc, inputClass,
  } = model;
  return (
    <>
      <div>
        <h1 className="text-2xl font-semibold tracking-tight text-primary">
          3. Tools & Trust
        </h1>
        <p className="mt-1 text-[13px] text-secondary">
          Configure generation permissions, Personal Brain scope, and
          artifact destination.
        </p>
      </div>

      <Card variant="form">
        <div className="space-y-2.5">
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Generation Tools
          </div>

          <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
            <div>
              <div className="text-[13px] font-medium text-primary">
                Image Generation ({imageModel})
              </div>
              <div className="text-xs text-secondary">
                Calls configured provider with automatic fallback on
                429/5xx
              </div>
            </div>
            <PolicyBadge policy="allowed" />
          </div>

          <div className="flex items-center justify-between gap-4 rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
            <div className="min-w-0 flex-1 space-y-1.5">
              <div className="text-[13px] font-medium text-primary">
                Save Artifacts Locally
              </div>
              <div className="flex items-center gap-2">
                <span className="shrink-0 font-mono text-[11px] text-muted">
                  ~/.config/nexus/artifacts/
                </span>
                <input
                  type="text"
                  value={outputDestination}
                  onChange={(e) =>
                    setOutputDestination(e.target.value)
                  }
                  placeholder={defaultDestination}
                  className="w-full max-w-[200px] rounded border border-border-subtle bg-surface px-2 py-1 font-mono text-[11px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                />
              </div>
            </div>
            <PolicyBadge policy="allowed" />
          </div>

          <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
            <div>
              <div className="text-[13px] font-medium text-primary">
                Reference Image Policy
              </div>
              <div className="text-xs text-secondary">
                Controls reading local style reference files
              </div>
            </div>
            <Select
              ariaLabel="Reference image policy"
              size="sm"
              align="right"
              className="w-28"
              value={refImagePolicy}
              onChange={(val) => setRefImagePolicy(val as "allowed" | "ask")}
              options={[
                { value: "allowed", label: "Allowed", dot: "mint" },
                { value: "ask", label: "Ask", dot: "amber" },
              ]}
            />
          </div>

          <div className="flex items-center justify-between gap-3 rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
            <div>
              <div className="text-[13px] font-medium text-primary">
                Transfer private reference images to cloud model
              </div>
              <div className="text-xs text-secondary">
                Gates uploading private local reference images (`Ask` triggers Approval Inbox)
              </div>
            </div>
            <Select
              ariaLabel="Reference transfer policy"
              size="sm"
              align="right"
              className="w-28"
              value={referenceTransferPolicy}
              onChange={(val) =>
                setReferenceTransferPolicy(val as ToolPermission)
              }
              options={[
                { value: "allow", label: "Allowed", dot: "mint" },
                { value: "ask", label: "Ask", dot: "amber" },
                { value: "deny", label: "Denied", dot: "danger" },
              ]}
            />
          </div>
        </div>

        <div className="space-y-2.5 border-t border-border-subtle pt-4">
          <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
            Personal Brain Context Scope
          </div>
          <div className="space-y-1.5">
            {(memories.length > 0
              ? memories.map((m) => m.path)
              : ["projects/game-art-bible.md", "profile.md"]
            ).map((docPath) => {
              const checked = selectedBrain.includes(docPath);
              return (
                <div
                  key={docPath}
                  onClick={() => toggleBrainDoc(docPath)}
                  className="flex cursor-pointer items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs transition-colors hover:border-border-strong"
                >
                  <span className="font-mono text-primary">{docPath}</span>
                  <div onClick={(e) => e.stopPropagation()}>
                    <Checkbox
                      checked={checked}
                      ariaLabel={`Include ${docPath}`}
                      onChange={() => toggleBrainDoc(docPath)}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        <label className="block space-y-1.5 border-t border-border-subtle pt-4">
          <span className="text-xs font-medium text-secondary">
            Generation Budget Cap Note
          </span>
          <input
            type="text"
            value={genBudgetCap}
            onChange={(e) => setGenBudgetCap(e.target.value)}
            className={inputClass}
          />
        </label>
      </Card>
    </>
  );
}
