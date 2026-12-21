import { BookOpen, Plug, Shield } from "lucide-react";
import { Card, PolicyBadge, Select } from "../../../../components/ui";
import type { ToolPermission, WorkspaceAccess } from "../../../../types";
import { DEFAULT_EXTERNAL_PERMISSIONS } from "../../external";
import { type ExternalAgentWizardModel } from "../../hooks/useExternalAgentWizard";

const ACCESS_OPTIONS: Array<{
  id: WorkspaceAccess;
  title: string;
  hint: string;
}> = [
  {
    id: "read_only",
    title: "Read-only (Recommended)",
    hint: "Strictly denies workspace file writes; ideal for security audits.",
  },
  {
    id: "worktree",
    title: "Isolated Worktree",
    hint: "Codex and Claude Code edit a separate branch. Your main checkout stays untouched until approval.",
  },
  {
    id: "direct",
    title: "Direct Write",
    hint: "Direct root access; file mutations still governed by policy.",
  },
];

export function ToolsTrustStep({ model }: { model: ExternalAgentWizardModel }) {
  const {
    workspaceAccess,
    setWorkspaceAccess,
    toolPermissions,
    setToolPolicy,
    mcpServers,
    selectedMcp,
    toggleMcp,
    memories,
    selectedBrain,
    toggleBrain,
  } = model;

  return (
    <Card variant="spacious">
      <div>
        <h2 className="text-base font-semibold text-primary">
          3. Tools, Workspace Access &amp; Trust
        </h2>
        <p className="mt-0.5 text-xs text-secondary">
          Configure workspace isolation boundaries, 3-tier tool permissions,
          connected MCP plugins, and Personal Brain context.
        </p>
      </div>

      {/* Workspace Access Policy */}
      <div>
        <label className="block text-xs font-medium text-secondary">
          Workspace Isolation Policy
        </label>
        <div className="mt-1.5 grid grid-cols-1 gap-2 sm:grid-cols-3">
          {ACCESS_OPTIONS.map((opt) => {
            const active = workspaceAccess === opt.id;
            return (
              <button
                key={opt.id}
                type="button"
                onClick={() => setWorkspaceAccess(opt.id)}
                className={`rounded-xl border p-3 text-left transition-colors ${
                  active
                    ? "border-mint/50 bg-mint-bg/40"
                    : "border-border-subtle bg-canvas hover:border-border-strong"
                }`}
              >
                <div className="text-xs font-semibold text-primary">
                  {opt.title}
                </div>
                <p className="mt-1 text-[11px] leading-relaxed text-secondary">
                  {opt.hint}
                </p>
              </button>
            );
          })}
        </div>
      </div>

      {/* Tool Permission Matrix */}
      <div>
        <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-secondary">
          <Shield className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          Tool Permission Matrix
        </div>
        <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
          {DEFAULT_EXTERNAL_PERMISSIONS.map((item) => {
            const fixed = workspaceAccess === "worktree" && ["filesystem:delete", "git:push"].includes(item.key);
            const current = fixed ? item.defaultPolicy : toolPermissions[item.key] ?? item.defaultPolicy;
            return (
              <div
                key={item.key}
                className="flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5"
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="text-xs font-medium text-primary">
                      {item.label}
                    </span>
                    <span className="font-mono text-[11px] text-muted">
                      {item.key}
                    </span>
                  </div>
                  <p className="text-[11px] text-muted">{item.hint}</p>
                </div>

                <div className="flex items-center gap-2">
                  <PolicyBadge policy={current} />
                  <Select
                    ariaLabel={`${item.label} permission`}
                    size="sm"
                    align="right"
                    className="w-28"
                    disabled={fixed}
                    value={current}
                    onChange={(val) =>
                      setToolPolicy(item.key, val as ToolPermission)
                    }
                    options={[
                      { value: "allow", label: "Allowed", dot: "mint" },
                      { value: "ask", label: "Ask", dot: "amber" },
                      { value: "deny", label: "Denied", dot: "danger" },
                    ]}
                  />
                </div>
              </div>
            );
          })}
        </div>
      </div>

      {/* Connected Plugins */}
      <div>
        <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-secondary">
          <Plug className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          Connected MCP Plugins (for output export)
        </div>
        <div className="flex flex-wrap gap-2">
          {mcpServers.length === 0 ? (
            <span className="text-xs text-muted">
              No MCP servers loaded (e.g. google-sheets).
            </span>
          ) : (
            mcpServers.map((srv) => {
              const checked = selectedMcp.includes(srv.id);
              return (
                <button
                  key={srv.id}
                  type="button"
                  onClick={() => toggleMcp(srv.id)}
                  className={`rounded-full border px-3 py-1 text-xs transition-colors ${
                    checked
                      ? "border-mint/50 bg-mint-bg text-mint"
                      : "border-border-subtle bg-canvas text-secondary hover:border-border-strong"
                  }`}
                >
                  {srv.label}
                </button>
              );
            })
          )}
        </div>
      </div>

      {/* Memory & Data Summary */}
      <div>
        <div className="mb-2 flex items-center gap-1.5 text-xs font-medium text-secondary">
          <BookOpen className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
          Authorized Personal Brain Docs
        </div>
        {memories.length === 0 ? (
          <p className="text-xs text-muted">No Personal Brain documents found.</p>
        ) : (
          <div className="flex flex-wrap gap-1.5">
            {memories.map((doc) => {
              const active = selectedBrain.includes(doc.path);
              return (
                <button
                  key={doc.path}
                  type="button"
                  onClick={() => toggleBrain(doc.path)}
                  className={`rounded-full border px-2.5 py-0.5 font-mono text-[11px] transition-colors ${
                    active
                      ? "border-mint/50 bg-mint-bg text-mint"
                      : "border-border-subtle bg-canvas text-secondary hover:border-border-strong"
                  }`}
                >
                  {doc.path}
                </button>
              );
            })}
          </div>
        )}
        <p className="mt-2 text-[11px] text-muted">
          Data sovereignty guarantee: API keys (OPENAI_API_KEY, GEMINI_API_KEY,
          auth.json) are stripped before spawning external CLI processes.
        </p>
      </div>
    </Card>
  );
}
