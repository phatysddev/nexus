import { Box, Laptop, Server, Shield } from "lucide-react";
import { StatusPill } from "../../../../components/ui";
import type {
  ExecutionRuntime,
  RemoteRuntimeSummary,
  SandboxNetworkMode,
  WorkspaceAccess,
} from "../../../../types";

interface RuntimeModeSelectorProps {
  executionRuntime: ExecutionRuntime;
  onChangeRuntime: (next: ExecutionRuntime) => void;
  workspaceAccess: WorkspaceAccess;
  remoteServerId: string;
  onChangeRemoteServerId: (next: string) => void;
  remoteServers: RemoteRuntimeSummary[];
  sandboxImage: string;
  onChangeSandboxImage: (next: string) => void;
  sandboxNetworkMode: SandboxNetworkMode | "";
  onChangeSandboxNetworkMode: (next: SandboxNetworkMode | "") => void;
}

const RUNTIME_OPTIONS = [
  {
    id: "local" as const,
    title: "Local Runtime",
    hint: "Runs CLI subprocess on host with stripped env secrets.",
    Icon: Laptop,
  },
  {
    id: "docker_sandbox" as const,
    title: "Local Sandbox (Docker)",
    hint: "Hardened container (`--cap-drop=ALL`, read-only rootfs).",
    Icon: Box,
  },
  {
    id: "remote" as const,
    title: "Remote Runtime (NEXUS Server)",
    hint: "Dispatches to an authenticated `nexus serve` worker.",
    Icon: Server,
  },
];

export function RuntimeModeSelector({
  executionRuntime,
  onChangeRuntime,
  workspaceAccess,
  remoteServerId,
  onChangeRemoteServerId,
  remoteServers,
  sandboxImage,
  onChangeSandboxImage,
  sandboxNetworkMode,
  onChangeSandboxNetworkMode,
}: RuntimeModeSelectorProps) {
  const effectiveNetwork = sandboxNetworkMode || "none";
  const mountBadge =
    workspaceAccess === "read_only"
      ? "Read-only mount"
      : workspaceAccess === "worktree"
        ? "Worktree mount"
        : "Direct access";

  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <label className="block text-xs font-medium text-secondary">
          Execution Runtime
        </label>
        <div className="flex flex-wrap items-center gap-1.5">
          {executionRuntime === "docker_sandbox" && (
            <StatusPill
              tone={effectiveNetwork === "none" ? "mint" : "amber"}
              label={
                effectiveNetwork === "none"
                  ? "Network isolated"
                  : "Bridge network"
              }
            />
          )}
          <StatusPill
            tone={workspaceAccess === "read_only" ? "mint" : "amber"}
            label={mountBadge}
          />
        </div>
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
        {RUNTIME_OPTIONS.map(({ id, title, hint, Icon }) => {
          const active = executionRuntime === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onChangeRuntime(id)}
              className={`rounded-xl border p-3 text-left transition-colors ${
                active
                  ? "border-mint/50 bg-mint-bg/40"
                  : "border-border-subtle bg-canvas hover:border-border-strong"
              }`}
            >
              <div className="flex items-center gap-2 text-xs font-semibold text-primary">
                <Icon
                  className={`h-4 w-4 shrink-0 ${active ? "text-mint" : "text-muted"}`}
                  strokeWidth={1.75}
                />
                <span>{title}</span>
              </div>
              <p className="mt-1 text-[11px] text-secondary">{hint}</p>
            </button>
          );
        })}
      </div>

      {executionRuntime === "docker_sandbox" && (
        <div className="grid grid-cols-1 gap-3 rounded-xl border border-border-subtle bg-canvas p-3 sm:grid-cols-2">
          <label className="block text-[11px] text-muted">
            Container Image Override (optional)
            <input
              type="text"
              value={sandboxImage}
              onChange={(e) => onChangeSandboxImage(e.target.value)}
              placeholder="Default from Settings → Runtime (ubuntu:24.04)"
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
            />
          </label>
          <label className="block text-[11px] text-muted">
            Container Network Override
            <select
              value={sandboxNetworkMode}
              onChange={(e) =>
                onChangeSandboxNetworkMode(
                  e.target.value as SandboxNetworkMode | "",
                )
              }
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
            >
              <option value="">Use Runtime default (none / isolated)</option>
              <option value="none">Network isolated (none)</option>
              <option value="bridge">Bridge (outbound allowed)</option>
            </select>
          </label>
        </div>
      )}

      {executionRuntime === "remote" && (
        <div className="space-y-2 rounded-xl border border-border-subtle bg-canvas p-3">
          <div className="flex items-center gap-1.5 text-[11px] text-secondary">
            <Shield className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
            <span>
              Remote diffs and external writes always pause at the local Approval Gate.
            </span>
          </div>
          <label className="block text-[11px] text-muted">
            Target NEXUS Server
            <select
              value={remoteServerId}
              onChange={(e) => onChangeRemoteServerId(e.target.value)}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
            >
              <option value="">Select configured remote server…</option>
              {remoteServers.map((srv) => (
                <option key={srv.id} value={srv.id}>
                  {srv.name} ({srv.url})
                </option>
              ))}
            </select>
          </label>
        </div>
      )}
    </div>
  );
}
