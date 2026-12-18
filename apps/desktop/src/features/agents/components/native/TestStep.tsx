import { CheckCircle2, Mail, Play, Sparkles, XCircle } from "lucide-react";
import { Card, StatusPill } from "../../../../components/ui";
import { formatThb } from "../../../../lib/format";
import { type NativeAgentWizardModel } from "../../hooks/useNativeAgentWizard";

export function TestStep({ model }: { model: NativeAgentWizardModel }) {
  const {
    name, testPrompt, setTestPrompt, testing,
    testResult, handleRunSyntheticTest,
  } = model;
  return (
    <Card variant="form">
      <div className="flex items-start justify-between gap-3">
        <div>
          <h2 className="text-base font-semibold text-primary">
            4. Synthetic Verification &amp; Activate
          </h2>
          <p className="mt-0.5 text-xs text-secondary">
            Run a deterministic test against bundled synthetic receipt
            fixtures before activating{" "}
            <code className="font-mono text-primary">@{name}</code>.
          </p>
        </div>
        <StatusPill
          tone={testResult?.passed ? "mint" : "amber"}
          dot
          label={
            testResult?.passed ? "Test passed" : "Test required"
          }
        />
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <input
          type="text"
          value={testPrompt}
          onChange={(e) => setTestPrompt(e.target.value)}
          className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
        />
        <button
          type="button"
          onClick={() => void handleRunSyntheticTest()}
          disabled={testing}
          className="inline-flex items-center gap-1.5 rounded-lg bg-mint px-3.5 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
        >
          <Play className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>{testing ? "Running…" : "Run test"}</span>
        </button>
      </div>

      {testResult && (
        <div className="space-y-4 rounded-xl border border-border-subtle bg-canvas p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="inline-flex items-center gap-1.5 text-xs font-medium text-primary">
              <Sparkles
                className="h-3.5 w-3.5 text-mint"
                strokeWidth={1.75}
              />
              {testResult.statusMessage}
            </span>
            {testResult.citations.map((c) => (
              <span
                key={c.serverId}
                className="inline-flex items-center gap-1 rounded-full border border-border-subtle bg-surface px-2.5 py-0.5 text-[11px] text-secondary"
              >
                <Mail
                  className="h-3 w-3 text-mint"
                  strokeWidth={1.75}
                />
                {c.label} · {c.count} sources
              </span>
            ))}
          </div>

          {/* Checklist */}
          <div className="space-y-1.5">
            {testResult.checks.map((chk) => (
              <div
                key={chk.label}
                className="flex items-start justify-between gap-3 rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs"
              >
                <div className="flex items-center gap-2">
                  {chk.passed ? (
                    <CheckCircle2
                      className="h-4 w-4 shrink-0 text-mint"
                      strokeWidth={1.75}
                    />
                  ) : (
                    <XCircle
                      className="h-4 w-4 shrink-0 text-danger"
                      strokeWidth={1.75}
                    />
                  )}
                  <span className="font-medium text-primary">
                    {chk.label}
                  </span>
                </div>
                <span className="font-mono text-[11px] text-secondary">
                  {chk.detail}
                </span>
              </div>
            ))}
          </div>

          {/* Preview response */}
          <div className="rounded-lg border border-border-subtle bg-surface p-3">
            <div className="mb-1.5 flex items-center justify-between text-[11px] text-muted">
              <span>{testResult.currency} Summary Preview</span>
              <span className="font-mono text-mint">
                {formatThb(testResult.totalMonthlyThb)}{" "}
                {testResult.currency}/mo
              </span>
            </div>
            <pre className="overflow-x-auto whitespace-pre-wrap font-mono text-[11px] leading-relaxed text-primary">
              {testResult.previewMarkdown}
            </pre>
          </div>
        </div>
      )}
    </Card>
  );
}
