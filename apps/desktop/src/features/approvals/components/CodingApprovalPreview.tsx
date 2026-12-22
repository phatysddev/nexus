import type { ApprovalRecord } from "../../../types";
import { CodeChangesPreview, parseCodeChanges } from "./CodeChanges";

export function isCodingApproval(item: ApprovalRecord) {
  return item.serverId === "builtin" &&
    (item.toolName === "project_write_file" || item.toolName === "shell_run");
}

function readPreview(raw: string): Record<string, unknown> {
  try {
    const result: unknown = JSON.parse(raw);
    return result && typeof result === "object" ? result as Record<string, unknown> : {};
  } catch {
    return {};
  }
}

export function CodingApprovalPreview({ item }: { item: ApprovalRecord }) {
  const payload = readPreview(item.payloadJson);
  const context = (
    <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1.5 text-xs">
      <dt className="text-muted">Project</dt>
      <dd className="break-words text-primary">{item.projectName}</dd>
      {item.toolName === "project_write_file" ? (
        <>
          <dt className="text-muted">Mode</dt>
          <dd className="font-mono text-primary">{String(payload.mode ?? "")}</dd>
        </>
      ) : (
        <>
          <dt className="text-muted">Working directory</dt>
          <dd className="break-all font-mono text-primary">{String(payload.cwd ?? "")}</dd>
          <dt className="text-muted">Timeout</dt>
          <dd className="font-mono text-primary">{String(payload.timeoutSecs ?? "")} s</dd>
        </>
      )}
    </dl>
  );

  if (item.toolName === "project_write_file") {
    const diff = parseCodeChanges(item);
    return (
      <div className="min-w-0 space-y-2">
        {context}
        {payload.workspaceAccess === "worktree" && (
          <p className="text-xs text-secondary">Stages this change in an isolated worktree for branch or patch review.</p>
        )}
        {diff ? <CodeChangesPreview diff={diff} /> : <p className="text-xs text-danger">Code preview unavailable.</p>}
      </div>
    );
  }

  const args = Array.isArray(payload.args) ? payload.args.filter((arg): arg is string => typeof arg === "string") : [];
  const command = [String(payload.program ?? ""), ...args.map((arg) => JSON.stringify(arg))].join(" ");
  return (
    <div className="min-w-0 space-y-2">
      <pre className="max-h-36 overflow-auto whitespace-pre-wrap break-all rounded-lg border border-border-subtle bg-canvas p-2 text-xs text-primary">
        <code>{command}</code>
      </pre>
      {context}
      {payload.strippedEnv === true && <p className="text-xs text-secondary">Env secrets stripped</p>}
    </div>
  );
}
