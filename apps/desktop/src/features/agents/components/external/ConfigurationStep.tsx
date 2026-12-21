import { FolderOpen } from "lucide-react";
import { Button, Card, Select, StatusPill } from "../../../../components/ui";
import type { SessionStrategy } from "../../../../types";
import { type ExternalAgentWizardModel } from "../../hooks/useExternalAgentWizard";
import { AdapterCheckCard } from "./AdapterCheckCard";
import { RuntimeModeSelector } from "./RuntimeModeSelector";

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
    remoteServerId,
    setRemoteServerId,
    remoteServers,
    sandboxImage,
    setSandboxImage,
    sandboxNetworkMode,
    setSandboxNetworkMode,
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

      <RuntimeModeSelector
        executionRuntime={executionRuntime}
        onChangeRuntime={setExecutionRuntime}
        workspaceAccess={workspaceAccess}
        remoteServerId={remoteServerId}
        onChangeRemoteServerId={setRemoteServerId}
        remoteServers={remoteServers}
        sandboxImage={sandboxImage}
        onChangeSandboxImage={setSandboxImage}
        sandboxNetworkMode={sandboxNetworkMode}
        onChangeSandboxNetworkMode={setSandboxNetworkMode}
      />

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

        <div className="space-y-1.5 text-xs text-secondary">
          <label className="block">Workspace access</label>
          <Select
            ariaLabel="Workspace access"
            value={workspaceAccess}
            onChange={(val) =>
              model.setWorkspaceAccess(val as typeof workspaceAccess)
            }
            options={[
              { value: "read_only", label: "Read-only", dot: "mint" },
              { value: "worktree", label: "Isolated Worktree", dot: "amber" },
              ...(workspaceAccess === "direct"
                ? [{ value: "direct", label: "Direct Write", dot: "danger" as const }]
                : []),
            ]}
          />
          <p className="text-[11px] text-muted">
            Worktree edits stay separate from your main checkout until review.
          </p>
        </div>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <div className="space-y-1">
            <label className="block text-[11px] text-muted">
              Linked Project (Library / Projects)
            </label>
            <Select
              ariaLabel="Linked Project"
              value={projectId}
              onChange={handleSelectProject}
              options={[
                { value: "", label: "Custom workspace path" },
                ...projects.map((p) => ({
                  value: p.id,
                  label: `${p.name} (${p.defaultAccess})`,
                })),
              ]}
            />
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
        <div className="space-y-1.5">
          <label className="block text-xs font-medium text-secondary">
            Session Strategy
          </label>
          <Select
            ariaLabel="Session Strategy"
            mono
            value={sessionStrategy}
            onChange={(val) => setSessionStrategy(val as SessionStrategy)}
            options={[
              { value: "new_per_run", label: "new_per_run (isolated)", mono: true },
              { value: "reuse_workspace", label: "reuse_workspace", mono: true },
            ]}
          />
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
