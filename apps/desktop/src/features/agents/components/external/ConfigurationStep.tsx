import { Cloud, FolderOpen, Laptop } from "lucide-react";
import { Button, Card, StatusPill } from "../../../../components/ui";
import type { SessionStrategy } from "../../../../types";
import { type ExternalAgentWizardModel } from "../../hooks/useExternalAgentWizard";
import { AdapterCheckCard } from "./AdapterCheckCard";

export function ConfigurationStep({
  model,
}: {
  model: ExternalAgentWizardModel;
}) {
  const {
    executablePath,
    setExecutablePath,
    extraArgsInput,
    setExtraArgsInput,
    syntheticMode,
    setSyntheticMode,
    detecting,
    savingOverride,
    testingConn,
    detection,
    connectionTest,
    handleDetect,
    handleSaveAdapterOverride,
    handleTestConnection,
    executionRuntime,
    setExecutionRuntime,
    projects,
    projectId,
    handleSelectProject,
    workspacePath,
    setWorkspacePath,
    workspaceAccess,
    handlePickWorkspace,
    timeoutMins,
    setTimeoutMins,
    maxConcurrentRuns,
    setMaxConcurrentRuns,
    sessionStrategy,
    setSessionStrategy,
    systemPrompt,
    setSystemPrompt,
  } = model;

  return (
    <Card variant="spacious">
      <div>
        <h2 className="text-base font-semibold text-primary">
          2. Runtime, Detection &amp; Workspace Scoping
        </h2>
        <p className="mt-0.5 text-xs text-secondary">
          Verify the local CLI binary, choose runtime mode, and lock the
          agent to a workspace root.
        </p>
      </div>

      <AdapterCheckCard
        executablePath={executablePath}
        onExecutablePathChange={setExecutablePath}
        extraArgsInput={extraArgsInput}
        onExtraArgsInputChange={setExtraArgsInput}
        syntheticMode={syntheticMode}
        onSyntheticModeChange={setSyntheticMode}
        detecting={detecting}
        savingOverride={savingOverride}
        testingConn={testingConn}
        detection={detection}
        connectionTest={connectionTest}
        onDetect={() => void handleDetect()}
        onSaveOverride={() => void handleSaveAdapterOverride()}
        onTestConnection={() => void handleTestConnection()}
      />

      <div>
        <label className="block text-xs font-medium text-secondary">
          Execution Runtime
        </label>
        <div className="mt-1.5 grid grid-cols-2 gap-3">
          {(
            [
              [
                "local",
                "Local Runtime",
                "Runs CLI subprocess on host with stripped env secrets.",
                Laptop,
              ],
              [
                "cloud",
                "Cloud Runtime",
                "Delegates via provider cloud task endpoint (requires approval).",
                Cloud,
              ],
            ] as const
          ).map(([id, title, hint, Icon]) => {
            const active = executionRuntime === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setExecutionRuntime(id)}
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
                  {title}
                </div>
                <p className="mt-1 text-[11px] text-secondary">{hint}</p>
              </button>
            );
          })}
        </div>
      </div>

      <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium text-primary">
            Scoped Workspace
          </span>
          <StatusPill
            tone={workspaceAccess === "read_only" ? "mint" : "amber"}
            label={workspaceAccess === "read_only" ? "Read-only" : workspaceAccess}
          />
        </div>

        <label className="block text-xs text-secondary">Workspace access
          <select value={workspaceAccess} onChange={e => model.setWorkspaceAccess(e.target.value as typeof workspaceAccess)}
            className="my-2 block w-full rounded-lg border border-border-subtle bg-surface p-2 text-primary">
            <option value="read_only">Read-only</option>
            <option value="worktree">Isolated Worktree</option>
            {workspaceAccess === "direct" && <option value="direct">Direct Write</option>}
          </select>
          Worktree edits stay separate from your main checkout until review.
        </label>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div>
            <label className="block text-[11px] text-muted">
              Linked Project (Library / Projects)
            </label>
            <select
              value={projectId}
              onChange={(e) => handleSelectProject(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs text-primary focus:border-border-strong focus:outline-none"
            >
              <option value="">Custom workspace path</option>
              {projects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name} ({p.defaultAccess})
                </option>
              ))}
            </select>
          </div>

          <div>
            <label className="block text-[11px] text-muted">
              Workspace Directory
            </label>
            <div className="mt-1 flex gap-2">
              <input
                type="text"
                value={workspacePath}
                onChange={(e) => setWorkspacePath(e.target.value)}
                placeholder="/path/to/repo"
                className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface px-3 py-2 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
              />
              <Button
                variant="secondary"
                onClick={() => void handlePickWorkspace()}
              >
                <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
              </Button>
            </div>
          </div>
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        <div>
          <label className="block text-xs font-medium text-secondary">
            Timeout (mins)
          </label>
          <input
            type="number"
            min={1}
            max={240}
            value={timeoutMins}
            onChange={(e) => setTimeoutMins(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
          />
        </div>
        <div>
          <label className="block text-xs font-medium text-secondary">
            Max Concurrent Runs
          </label>
          <input
            type="number"
            min={1}
            max={8}
            value={maxConcurrentRuns}
            onChange={(e) => setMaxConcurrentRuns(e.target.value)}
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
          />
        </div>
        <div>
          <label className="block text-xs font-medium text-secondary">
            Session Strategy
          </label>
          <select
            value={sessionStrategy}
            onChange={(e) =>
              setSessionStrategy(e.target.value as SessionStrategy)
            }
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-xs text-primary focus:border-border-strong focus:outline-none"
          >
            <option value="new_per_run">new_per_run (isolated)</option>
            <option value="reuse_workspace">reuse_workspace</option>
          </select>
        </div>
      </div>

      <div>
        <label className="block text-xs font-medium text-secondary">
          Agent Instructions (Injected System Prompt)
        </label>
        <textarea
          rows={3}
          value={systemPrompt}
          onChange={(e) => setSystemPrompt(e.target.value)}
          className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
        />
      </div>
    </Card>
  );
}
