import { useState } from "react";
import { Button, PolicyBadge, Section } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import type { McpServerSummary, McpTool, ToolPermission } from "../../../../types";
import { listMcpTools } from "../../api";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { Disclosure } from "./StudioFields";

const policies = [
  { value: "allow", label: "Allowed" },
  { value: "ask", label: "Ask" },
  { value: "deny", label: "Denied" },
] as const;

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

export function ExternalPolicies({ model }: { model: StudioModel }) {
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
    ...Object.keys(permissions).filter((key) => key.startsWith(`${server.id}:`)).map((key) => key.slice(server.id.length + 1)).filter((key) => key !== "*")])];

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

  return <div className="min-w-0 space-y-2">
    <button type="button" aria-pressed={connected}
      className="studio-tile flex w-full items-center gap-2.5 px-3 py-2.5 text-left disabled:opacity-60"
      disabled={!connected && (server.synthetic || server.status !== "connected")}
      onClick={() => {
        if (connected) model.patch({ mcpServers: selected.filter((id) => id !== server.id) });
        else model.patch({ mcpServers: [...selected, server.id], toolPermissions: { ...permissions, [`${server.id}:*`]: "ask" } });
      }}>
      <span className="studio-selection-dot" aria-hidden />
      <span className="min-w-0 flex-1 wrap-anywhere text-xs font-medium text-primary">{server.label || server.id}</span>
      {!server.enabled && <span className="text-[11px] text-muted">Disabled</span>}
      {server.synthetic ? <span className="text-[11px] text-muted">Fixture</span>
        : server.enabled && server.status !== "connected" && <span className="text-[11px] text-muted">Setup required</span>}
    </button>
    {connected && <div className="studio-reveal space-y-2 rounded-lg border border-border-subtle bg-surface-recessed p-2.5">
      <Button variant="compact" disabled={busy || !server.enabled || !model.inTauri} onClick={() => void discover()}>
        {busy ? "Discovering…" : "Discover actions"}
      </Button>
      {known.map((name) => {
        const key = `${server.id}:${name}`;
        const base = tools.find((tool) => tool.name === name)?.permission ?? server.permissions[name] ?? server.defaultPermission;
        const inherited = permissions[`${server.id}:*`] === "ask" && base === "allow" ? "ask" : base;
        const perm = permissions[key] ?? permissions[name] ?? inherited;
        return <div key={name} className="flex flex-wrap items-center justify-between gap-2 border-t border-border-subtle pt-2">
          <span className="min-w-0 wrap-anywhere font-mono text-[11px] text-secondary">{name}</span>
          <ActionPolicy label={name} value={perm}
            onChange={(value) => model.patch({ toolPermissions: { ...permissions, [key]: value } })} />
        </div>;
      })}
    </div>}
  </div>;
}


export function StudioMcp({ model }: { model: StudioModel }) {
  const visible = model.servers.filter((server) => (server.enabled && !server.synthetic &&
    server.status !== "unconfigured" && server.status !== "reauth_required") || model.form.mcpServers?.includes(server.id));
  const remaining = model.servers.filter((server) => !visible.includes(server));
  const missing = model.form.mcpServers?.filter((id) => !model.servers.some((server) => server.id === id)) ?? [];

  return <div className="space-y-2.5">
    <div className="flex flex-wrap items-center justify-between gap-2">
      <h4 className="text-xs font-semibold text-primary">MCP Servers</h4>
      <Button variant="ghost" onClick={() => model.onOpenSettings("plugins")}>+ Manage MCP servers</Button>
    </div>
    <div className="studio-mcp-grid">
      {visible.map((server) => <ConnectedServer key={server.id} server={server} model={model} />)}
      {missing.map((id) => <button key={id} type="button" aria-pressed="true" className="studio-tile p-2.5 text-left text-xs"
        onClick={() => model.patch({ mcpServers: model.form.mcpServers?.filter((selected) => selected !== id) })}>
        {id} · unavailable · Remove
      </button>)}
    </div>
    {!visible.length && !missing.length && <p className="text-xs text-muted">No configured MCP servers.</p>}
    {!!remaining.length && <Disclosure title="Other MCP servers">
      <div className="studio-mcp-grid">
        {remaining.map((server) => <ConnectedServer key={server.id} server={server} model={model} />)}
      </div>
    </Disclosure>}
  </div>;
}
