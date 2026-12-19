import { CheckCircle2, Play, ShieldAlert } from "lucide-react";
import { Button, Card, StatusPill } from "../../../../components/ui";
import { EXTERNAL_ADAPTERS } from "../../external";
import { type ExternalAgentWizardModel } from "../../hooks/useExternalAgentWizard";

export function TestActivateStep({
  model,
}: {
  model: ExternalAgentWizardModel;
}) {
  const {
    adapter,
    name,
    executionRuntime,
    workspacePath,
    workspaceAccess,
    syntheticMode,
    setSyntheticMode,
    validating,
    validationResult,
    handleValidateSandbox,
  } = model;

  const adapterLabel =
    EXTERNAL_ADAPTERS.find((a) => a.id === adapter)?.name ?? adapter;

  return (
    <Card variant="spacious">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold text-primary">
            4. Sandbox Isolation Test &amp; Activate
          </h2>
          <p className="mt-0.5 text-xs text-secondary">
            Validate path traversal protection, read-only enforcement, and
            environment secret stripping before activating @{name}.
          </p>
        </div>

        <label className="flex items-center gap-2 text-[11px] text-secondary">
          <input
            type="checkbox"
            checked={syntheticMode}
            onChange={(e) => setSyntheticMode(e.target.checked)}
            className="rounded border-border-strong bg-canvas"
          />
          <span>Use synthetic adapter fixture</span>
        </label>
      </div>

      <dl className="grid grid-cols-2 gap-3 rounded-xl border border-border-subtle bg-canvas p-4 text-xs sm:grid-cols-4">
        <div>
          <dt className="text-muted">Adapter</dt>
          <dd className="mt-0.5 font-medium text-primary">{adapterLabel}</dd>
        </div>
        <div>
          <dt className="text-muted">Runtime</dt>
          <dd className="mt-0.5 capitalize text-primary">
            {executionRuntime}
          </dd>
        </div>
        <div>
          <dt className="text-muted">Access</dt>
          <dd className="mt-0.5 font-mono text-mint">{workspaceAccess}</dd>
        </div>
        <div>
          <dt className="text-muted">Workspace</dt>
          <dd className="mt-0.5 truncate font-mono text-secondary">
            {workspacePath || "(synthetic temp)"}
          </dd>
        </div>
      </dl>

      <div className="flex items-center justify-between rounded-xl border border-border-subtle bg-canvas px-4 py-3">
        <div className="text-xs text-secondary">
          Run deterministic sandbox validation checks against{" "}
          <span className="font-mono text-primary">
            {workspacePath || "synthetic fixture workspace"}
          </span>
          .
        </div>
        <Button
          variant="primarySmall"
          disabled={validating}
          onClick={() => void handleValidateSandbox()}
        >
          <span className="inline-flex items-center gap-1.5">
            <Play className="h-3.5 w-3.5" strokeWidth={1.75} />
            {validating ? "Validating…" : "Run sandbox validation"}
          </span>
        </Button>
      </div>

      {validationResult && (
        <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2 text-xs font-semibold text-primary">
              {validationResult.passed ? (
                <CheckCircle2 className="h-4 w-4 text-mint" strokeWidth={1.75} />
              ) : (
                <ShieldAlert className="h-4 w-4 text-danger" strokeWidth={1.75} />
              )}
              <span>{validationResult.summary}</span>
            </div>
            <StatusPill
              tone={validationResult.passed ? "mint" : "danger"}
              label={validationResult.passed ? "Passed" : "Blocked"}
            />
          </div>

          <div className="space-y-2">
            {validationResult.checks.map((check) => (
              <div
                key={check.id}
                className="flex items-start justify-between gap-3 rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs"
              >
                <div>
                  <div className="font-medium text-primary">{check.label}</div>
                  <div className="mt-0.5 text-[11px] text-secondary">
                    {check.detail}
                  </div>
                </div>
                <StatusPill
                  tone={check.passed ? "mint" : "danger"}
                  label={check.passed ? "Pass" : "Fail"}
                  dot={false}
                />
              </div>
            ))}
          </div>
        </div>
      )}
    </Card>
  );
}
