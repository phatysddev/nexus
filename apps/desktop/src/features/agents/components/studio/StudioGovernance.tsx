import { useState } from "react";
import { Button, Checkbox, ControlRow, PolicyBadge, Section, SegmentedControl, StatusPill, Switch } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import type { McpServerSummary, McpTool, ToolPermission } from "../../../../types";
import { listMcpTools } from "../../api";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { studioInput } from "../../studio";
import { ChipEditor, Disclosure, Field } from "./StudioFields";

export function StudioRouting({ model }: { model: StudioModel }) {
  const f = model.form;
  return <Section variant="bare" eyebrow="Auto-routing">
    <div className="rounded-lg border border-border-subtle bg-surface">
      <ControlRow label="Include in Chat Auto-Routing">
        <Switch label="Include in Chat Auto-Routing" hideLabel checked={f.autoRouteEnabled !== false}
          onChange={(autoRouteEnabled) => model.patch({ autoRouteEnabled })} />
      </ControlRow>
    </div>
    <ChipEditor label="Routing tags" values={f.routingTags} onChange={(routingTags) => model.patch({ routingTags })} />
    <ChipEditor label="Capabilities" values={f.capabilities} onChange={(capabilities) => model.patch({ capabilities })} />
    <Disclosure title="Routing & avoid examples">
      <ExampleList label="Routing examples" hint="Prompts that should match this agent." value={f.routingExamples}
        onChange={(routingExamples) => model.patch({ routingExamples })} />
      <ExampleList label="Avoid / negative examples" hint="Prompts that should stay in general chat." value={f.antiRoutingExamples}
        onChange={(antiRoutingExamples) => model.patch({ antiRoutingExamples })} />
    </Disclosure>
  </Section>;
}

function ExampleList({ label, hint, value, onChange }: {
  label: string; hint: string; value?: string[]; onChange: (value: string[]) => void;
}) {
  return <Field label={label}>
    <span className="block text-[11px] font-normal text-muted">{hint} One prompt per line.</span>
    <textarea rows={3} className={`${studioInput} resize-y`} value={value?.join("\n") ?? ""}
      onChange={(e) => onChange(e.target.value.split("\n"))} />
  </Field>;
}

const policies = [
  { value: "allow", label: "Allowed" },
  { value: "ask", label: "Ask" },
  { value: "deny", label: "Denied" },
] as const;

export function enabledToolCount(model: StudioModel) {
  return model.servers.filter((server) => model.form.mcpServers?.includes(server.id) && server.enabled)
    .reduce((count, server) => count + Object.keys(server.permissions).length, 0);
}

function ActionPolicy({ label, value, allowed = ["allow", "ask", "deny"], onChange }: {
  label: string; value: ToolPermission; allowed?: ToolPermission[]; onChange: (value: ToolPermission) => void;
}) {
  return <div role="group" aria-label={`Policy for ${label}`} className="flex gap-1">
    {policies.filter((policy) => allowed.includes(policy.value)).map((policy) =>
      <button type="button" key={policy.value} aria-pressed={value === policy.value} aria-label={policy.label}
        onClick={() => onChange(policy.value)} className="rounded-md px-1 text-[11px] text-muted hover:text-primary">
        {value === policy.value ? <PolicyBadge policy={policy.value} /> : policy.label}
      </button>)}
  </div>;
}

const externalActions: Array<[string, string, ToolPermission]> = [
  ["filesystem:read", "Workspace read", "allow"],
  ["git:diff", "Git status & diff", "allow"],
  ["filesystem:write", "Workspace write", "ask"],
  ["terminal:exec", "Shell commands", "ask"],
  ["filesystem:delete", "Delete project files", "deny"],
  ["git:push", "Push Git commits", "ask"],
  ["secrets:read", "Read secrets", "deny"],
];

function ExternalPolicies({ model }: { model: StudioModel }) {
  const permissions = model.form.toolPermissions ?? {};
  return <Section variant="bare" eyebrow="External actions">
    {externalActions.map(([key, label, fallback]) => {
      const allowed: ToolPermission[] = key === "filesystem:delete" || key === "secrets:read" ? ["deny"]
        : key === "git:push" ? ["ask", "deny"] : ["allow", "ask", "deny"];
      const selected = permissions[key] ?? fallback;
      return <div key={key} className="flex flex-wrap items-center justify-between gap-2 border-b border-border-subtle pb-2 text-xs text-secondary">
        <span>{label}</span><ActionPolicy label={label} allowed={allowed}
          value={allowed.includes(selected) ? selected : fallback}
          onChange={(value) => model.patch({ toolPermissions: { ...permissions, [key]: value } })} />
      </div>;
    })}
  </Section>;
}

function ConnectedServer({ server, model }: { server: McpServerSummary; model: StudioModel }) {
  const [tools, setTools] = useState<McpTool[]>([]);
  const [busy, setBusy] = useState(false);
  const selected = model.form.mcpServers ?? [];
  const connected = selected.includes(server.id);
  const permissions = model.form.toolPermissions ?? {};
  const known = [...new Set([...Object.keys(server.permissions), ...tools.map((tool) => tool.name),
    ...Object.keys(permissions).filter((key) => key.startsWith(`${server.id}:`)).map((key) => key.slice(server.id.length + 1))])];

  async function discover() {
    setBusy(true);
    try {
      setTools(await listMcpTools(server.id));
    } catch (reason) {
      model.setError(redactSecrets(String(reason)));
    } finally {
      setBusy(false);
    }
  }

  return <div className="space-y-2 rounded-lg border border-border-subtle bg-surface-recessed p-3">
    <ControlRow compact label={server.label || server.id} description={server.synthetic ? "Fixture connector" : server.status}>
      <Switch label={`Connect ${server.label || server.id}`} hideLabel checked={connected}
        onChange={(enabled) => model.patch({ mcpServers: enabled ? [...selected, server.id] : selected.filter((id) => id !== server.id) })} />
    </ControlRow>
    {connected && <>
      <Button variant="compact" disabled={busy || !server.enabled || !model.inTauri} onClick={() => void discover()}>
        {busy ? "Discovering…" : "Discover actions"}
      </Button>
      {known.map((name) => {
        const key = `${server.id}:${name}`;
        const perm = permissions[key] ?? permissions[name] ?? server.permissions[name] ?? server.defaultPermission;
        return <div key={name} className="flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-2">
          <span className="min-w-0 wrap-anywhere font-mono text-[11px] text-secondary">{name}</span>
          <ActionPolicy label={name} value={perm}
            onChange={(value) => model.patch({ toolPermissions: { ...permissions, [key]: value } })} />
        </div>;
      })}
    </>}
  </div>;
}

function Limit({ label, value, min, step, onChange }: {
  label: string; value?: number | null; min: number; step: number; onChange: (value: number | null) => void;
}) {
  return <Field label={label}>
    <input className={studioInput} type="number" value={value ?? ""} placeholder="Default" min={min} step={step}
      onChange={(e) => onChange(e.target.value === "" ? null : Math.max(min, e.target.valueAsNumber))} />
  </Field>;
}

export function StudioGovernance({ model }: { model: StudioModel }) {
  const form = model.form;
  const count = enabledToolCount(model);
  const selectedCount = form.mcpServers?.length ?? 0;
  const access = form.workspaceAccess === "worktree" ? "Git worktree" : form.workspaceAccess === "direct" ? "Direct" : "Read-only";
  const toggleBrain = (path: string, enabled: boolean) => {
    const selection = form.brain ?? [];
    model.patch({ brain: enabled ? [...selection, path] : selection.filter((item) => item !== path) });
  };

  return <section className="rounded-xl border border-border-subtle bg-surface p-3">
    <Disclosure title="Trust, tools & guardrails" summary={
      <span className="studio-trust-summary flex flex-wrap justify-end gap-1">
        <StatusPill label={form.autonomy ?? "adaptive"} tone="neutral" />
        {model.kind === "external" && <StatusPill label={access} tone={access === "Read-only" ? "mint" : "amber"} />}
        <StatusPill label={count ? `${count} ${count === 1 ? "action" : "actions"}` : `${selectedCount} ${selectedCount === 1 ? "connector" : "connectors"}`} tone="neutral" />
      </span>
    }>
      <SegmentedControl ariaLabel="Autonomy" value={form.autonomy ?? "adaptive"}
        options={[{ value: "manual", label: "Manual" }, { value: "adaptive", label: "Adaptive" }, { value: "autonomous", label: "Autonomous" }]}
        onChange={(autonomy) => model.patch({ autonomy })} />
      {model.kind === "external" && <ExternalPolicies model={model} />}
      <Section variant="bare" eyebrow="Connected MCP tools">
        {!!model.draft?.suggested_tools.length && <p className="text-xs text-secondary">
          Suggested read workflows · {model.draft.suggested_tools.join(", ")}
        </p>}
        {model.servers.length ? model.servers.map((server) => <ConnectedServer key={server.id} server={server} model={model} />)
          : <p className="text-xs text-muted">No connectors available.</p>}
      </Section>
      <Section variant="bare" eyebrow="Personal Brain context">
        <div className="grid max-h-48 gap-2 overflow-auto">
          {model.memories.map((doc) => <Checkbox key={doc.path} label={doc.title} description={doc.path}
            checked={form.brain?.includes(doc.path) ?? false} onChange={(enabled) => toggleBrain(doc.path, enabled)} />)}
          {!model.memories.length && <p className="text-xs text-muted">No context documents available.</p>}
        </div>
      </Section>
      <Section variant="bare" eyebrow="Execution limits">
        <div className="studio-fields studio-fields--three">
          <Limit label="Max cost (USD)" min={0} step={0.01} value={form.executionBudgetUsd} onChange={(executionBudgetUsd) => model.patch({ executionBudgetUsd })} />
          <Limit label="Max duration (min)" min={1} step={1} value={form.maxDurationMins ?? (model.kind === "external" ? form.timeoutMins : null)}
            onChange={(maxDurationMins) => model.patch({
              maxDurationMins, ...(model.kind === "external" && { timeoutMins: maxDurationMins }),
            })} />
          <Limit label="Max tool calls" min={0} step={1} value={form.maxToolCalls} onChange={(maxToolCalls) => model.patch({ maxToolCalls })} />
        </div>
      </Section>
      <Field label="Proactive cron schedule">
        <input className={`${studioInput} font-mono`} placeholder="0 9 * * 1–5" value={form.schedule ?? ""}
          onChange={(e) => model.patch({ schedule: e.target.value })} />
        <span className="block text-[11px] font-normal text-muted">Quiet Hours apply. Schedule changes take effect when the runtime restarts.</span>
      </Field>
    </Disclosure>
  </section>;
}
