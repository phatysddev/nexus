import { useCallback, useEffect, useState } from "react";
import { Button, SegmentedControl } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import type { AdapterDetectionResult, ExternalAdapterKind } from "../../../../types";
import { runAdapterPreflight } from "../../api";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { studioInput } from "../../studio";
import { Disclosure, Field, SelectField } from "./StudioFields";
import { ExternalPolicies } from "./StudioMcp";

const adapters = [
  { value: "codex", label: "Codex" },
  { value: "claude_code", label: "Claude Code" },
  { value: "antigravity", label: "Antigravity" },
] as const;

export function StudioExternal({ model }: { model: StudioModel }) {
  const { inTauri, setError } = model;
  const form = model.form;
  const adapter = form.adapter;
  const [results, setResults] = useState<Partial<Record<ExternalAdapterKind, AdapterDetectionResult>>>({});
  const [checking, setChecking] = useState(false);

  const detect = useCallback(async (target?: ExternalAdapterKind, executablePath?: string | null) => {
    setChecking(true);
    try {
      const result = await runAdapterPreflight({ adapter: target, executablePath, synthetic: false });
      setResults((prev) => ({ ...prev, ...Object.fromEntries(result.filter((item) => !item.synthetic)
        .map((item) => [item.adapter, item])) }));
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setChecking(false);
    }
  }, [setError]);

  useEffect(() => {
    if (inTauri) void detect();
  }, [detect, inTauri]);

  return <div className="space-y-2.5 border-t border-border-subtle pt-4">
    <h4 className="text-xs font-semibold text-primary">External Agents (CLI / Bridge)</h4>
    <div className="studio-adapter-grid">
      {adapters.map(({ value, label }) => {
        const result = results[value];
        const status = result?.installed ? "Installed" : result ? "Unavailable" : checking ? "Detecting…" : "Unchecked";
        return <button key={value} type="button" aria-pressed={adapter === value}
          className="studio-tile min-w-0 space-y-1 px-3 py-2.5 text-left"
          onClick={() => model.selectAdapter(value)}>
          <span className="block text-xs font-medium text-primary">{label}</span>
          <span className="flex items-center gap-1.5 text-[11px] text-muted">
            <span aria-hidden className={`size-1.5 rounded-full ${result?.status === "ready" ? "bg-mint" : result ? "bg-amber" : "bg-border-strong"}`} />
            {status}
          </span>
        </button>;
      })}
    </div>
    {adapter && <div className="studio-reveal space-y-3 rounded-lg border border-border-subtle bg-surface p-3">
      <p className="text-xs font-medium text-secondary">Execution runtime</p>
      <SegmentedControl ariaLabel="Execution runtime" value={form.executionRuntime ?? "local"}
        onChange={(executionRuntime) => model.patch({ executionRuntime })} options={[
          { value: "local", label: "Local" }, { value: "docker_sandbox", label: "Container Sandbox" }, { value: "remote", label: "Remote" },
        ]} />
      {form.executionRuntime === "remote" && <SelectField label="Remote worker" value={form.remoteServerId}
        options={[{ value: "", label: "Select worker" }, ...model.remotes.filter((remote) => remote.enabled)
          .map((remote) => ({ value: remote.id, label: remote.name }))]}
        onChange={(value) => model.patch({ remoteServerId: value || null })} />}
      {form.executionRuntime === "docker_sandbox" && <Field label="Container image">
        <input className={studioInput} placeholder="Default sandbox image" value={form.sandboxImage ?? ""}
          onChange={(e) => model.patch({ sandboxImage: e.target.value })} />
      </Field>}
      <SelectField label="Registered project" value={model.projects.some((project) => project.id === form.projectId) ? form.projectId : ""}
        options={[{ value: "", label: "No project selected" }, ...model.projects.map((project) => ({ value: project.id, label: project.name }))]}
        onChange={(value) => model.patch({ projectId: value || null, workspacePath: null })} />
      <div className="flex flex-wrap items-end justify-between gap-2">
        <div className="min-w-0 flex-1 space-y-1.5">
          <p className="text-xs font-medium text-secondary">Workspace access</p>
          <SegmentedControl ariaLabel="Workspace access" value={form.workspaceAccess === "worktree" ? "worktree" : "read_only"}
            options={[{ value: "read_only", label: "Read-only" }, { value: "worktree", label: "Git worktree" }]}
            onChange={(workspaceAccess) => model.patch({ workspaceAccess })} />
          {form.workspaceAccess === "direct" && <p className="text-xs text-muted">Legacy direct access will be saved as read-only.</p>}
        </div>
        <Button variant="compact" disabled={checking || !inTauri}
          onClick={() => void detect(adapter, form.executablePath)}>
          {checking ? "Detecting…" : "Detect installation"}
        </Button>
      </div>
      <Disclosure title="External action policies"><ExternalPolicies model={model} /></Disclosure>
    </div>}
  </div>;
}
