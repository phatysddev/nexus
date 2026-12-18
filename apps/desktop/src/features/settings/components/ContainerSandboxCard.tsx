import { Box, RefreshCw, Shield } from "lucide-react";
import { Button, Card, StatusPill, ToggleSwitch } from "../../../components/ui";
import type {
  ContainerEngine,
  SandboxConfig,
  SandboxNetworkMode,
  SandboxStatusResponse,
} from "../../../types";

interface ContainerSandboxCardProps {
  sandboxStatus: SandboxStatusResponse | null;
  checking: boolean;
  saving: boolean;
  onRefresh: () => void;
  onUpdate: (next: SandboxConfig) => void;
}

const DEFAULT_SANDBOX: SandboxConfig = {
  enabled: false,
  engine: "docker",
  defaultImage: "ubuntu:24.04",
  networkMode: "none",
  memoryLimitMb: 2048,
  cpuLimit: 2.0,
  readOnlyRootfs: true,
};

export function ContainerSandboxCard({
  sandboxStatus,
  checking,
  saving,
  onRefresh,
  onUpdate,
}: ContainerSandboxCardProps) {
  const cfg = sandboxStatus?.config ?? DEFAULT_SANDBOX;
  const probe = sandboxStatus?.status ?? null;
  const tone = probe?.daemonResponsive
    ? "mint"
    : probe?.available
      ? "amber"
      : "neutral";
  const label = probe?.daemonResponsive
    ? `Ready · v${probe.version ?? "unknown"}`
    : probe?.available
      ? "Daemon stopped"
      : "Not installed";

  return (
    <Card variant="form">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Box className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">
              Container Sandbox (Docker / Podman)
            </h2>
            <p className="text-xs text-secondary">
              Runs external agents inside hardened rootless containers with dropped Linux capabilities.
            </p>
          </div>
        </div>
        <div className="flex items-center gap-2">
          <StatusPill tone={tone} label={label} dot />
          <Button variant="secondary" disabled={checking} onClick={onRefresh}>
            <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>{checking ? "Checking…" : "Detect"}</span>
          </Button>
        </div>
      </div>

      {probe && (
        <div className="rounded-xl border border-border-subtle bg-canvas px-4 py-2.5 text-xs text-secondary">
          <div>{probe.message}</div>
          {probe.remediationHint && (
            <div className="mt-1 text-[11px] text-amber">{probe.remediationHint}</div>
          )}
        </div>
      )}

      <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
        <div className="flex items-center justify-between gap-4">
          <div>
            <div className="text-xs font-medium text-primary">
              Enable Container Sandbox Runtime
            </div>
            <div className="text-[11px] text-muted">
              Isolates sandboxed agents with `--cap-drop=ALL` and `--security-opt=no-new-privileges`.
            </div>
          </div>
          <ToggleSwitch
            checked={cfg.enabled}
            disabled={saving}
            label="Enable container sandbox"
            onChange={(next) => onUpdate({ ...cfg, enabled: next })}
          />
        </div>

        <div className="grid grid-cols-1 gap-3 border-t border-border-subtle pt-3 sm:grid-cols-3">
          <label className="block text-[11px] text-muted">
            Engine
            <select
              value={cfg.engine}
              disabled={saving}
              onChange={(e) =>
                onUpdate({ ...cfg, engine: e.target.value as ContainerEngine })
              }
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
            >
              <option value="docker">Docker</option>
              <option value="podman">Podman</option>
            </select>
          </label>

          <label className="block text-[11px] text-muted">
            Default Image
            <input
              type="text"
              defaultValue={cfg.defaultImage}
              key={cfg.defaultImage}
              disabled={saving}
              onBlur={(e) => {
                const v = e.target.value.trim();
                if (v && v !== cfg.defaultImage) {
                  onUpdate({ ...cfg, defaultImage: v });
                }
              }}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </label>

          <label className="block text-[11px] text-muted">
            Network Isolation
            <select
              value={cfg.networkMode}
              disabled={saving}
              onChange={(e) =>
                onUpdate({
                  ...cfg,
                  networkMode: e.target.value as SandboxNetworkMode,
                })
              }
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
            >
              <option value="none">No network (zero-egress)</option>
              <option value="bridge">Bridge (outbound allowed)</option>
            </select>
          </label>
        </div>

        <div className="grid grid-cols-1 gap-3 border-t border-border-subtle pt-3 sm:grid-cols-3">
          <label className="block text-[11px] text-muted">
            Memory Limit (MiB)
            <input
              type="number"
              min={256}
              max={65536}
              step={256}
              defaultValue={cfg.memoryLimitMb}
              key={cfg.memoryLimitMb}
              disabled={saving}
              onBlur={(e) => {
                const v = Math.max(256, Number(e.target.value) || 2048);
                if (v !== cfg.memoryLimitMb) {
                  onUpdate({ ...cfg, memoryLimitMb: v });
                }
              }}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </label>

          <label className="block text-[11px] text-muted">
            CPU Cores Cap
            <input
              type="number"
              min={0.25}
              max={32}
              step={0.25}
              defaultValue={cfg.cpuLimit}
              key={cfg.cpuLimit}
              disabled={saving}
              onBlur={(e) => {
                const v = Math.max(0.25, Number(e.target.value) || 2);
                if (v !== cfg.cpuLimit) {
                  onUpdate({ ...cfg, cpuLimit: v });
                }
              }}
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
            />
          </label>

          <div className="flex items-center justify-between gap-3 rounded-lg border border-border-subtle bg-surface px-3 py-2">
            <div className="flex items-center gap-1.5 text-xs text-primary">
              <Shield className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
              <span>Read-only rootfs</span>
            </div>
            <ToggleSwitch
              checked={cfg.readOnlyRootfs}
              disabled={saving}
              label="Read-only root filesystem"
              onChange={(next) => onUpdate({ ...cfg, readOnlyRootfs: next })}
            />
          </div>
        </div>
      </div>
    </Card>
  );
}
