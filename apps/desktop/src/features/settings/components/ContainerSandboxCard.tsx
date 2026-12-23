import { RefreshCw } from "lucide-react";
import { Select, StatusDot, Switch } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import type {
  ContainerEngine,
  SandboxConfig,
  SandboxNetworkMode,
  SandboxStatusResponse,
} from "../../../types";
import {
  SettingsGroup,
  SettingsNumberStepper,
  SettingsRow,
} from "./SettingsPrimitives";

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
      : "muted";
  const label = probe?.daemonResponsive
    ? `Ready · v${probe.version ?? "unknown"}`
    : probe?.available
      ? "Daemon stopped"
      : "Not installed";

  return (
    <SettingsGroup
      title="Container sandbox"
      description="Run external agents inside hardened rootless Docker or Podman containers."
      className="mt-8"
      action={
        <div className="flex items-center gap-3 text-xs">
          <span
            className={`inline-flex items-center gap-1.5 ${
              tone === "mint"
                ? "text-mint"
                : tone === "amber"
                  ? "text-amber"
                  : "text-muted"
            }`}
          >
            <StatusDot tone={tone} />
            <span>{label}</span>
          </span>
          <button
            type="button"
            disabled={checking}
            onClick={onRefresh}
            className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:opacity-45"
          >
            <RefreshCw
              className={`h-3 w-3 ${checking ? "animate-spin" : ""}`}
              strokeWidth={1.75}
            />
            <span>{checking ? "Checking…" : "Detect"}</span>
          </button>
        </div>
      }
    >
      {probe && (
        <div className="py-2.5 text-xs text-muted">
          <div>{collapseEmbeddedHomePaths(probe.message)}</div>
          {probe.remediationHint && (
            <div className="mt-1 text-[11px] text-amber">
              {collapseEmbeddedHomePaths(probe.remediationHint)}
            </div>
          )}
        </div>
      )}

      <SettingsRow
        label="Enable container sandbox"
        description="Isolate agents with --cap-drop=ALL and no-new-privileges."
        control={
          <Switch
            checked={cfg.enabled}
            disabled={saving}
            label="Enable container sandbox"
            hideLabel
            onChange={(next) => onUpdate({ ...cfg, enabled: next })}
          />
        }
      />

      <SettingsRow
        label="Engine"
        control={
          <Select
            ariaLabel="Container engine"
            size="sm"
            align="right"
            value={cfg.engine}
            disabled={saving}
            onChange={(val) =>
              onUpdate({ ...cfg, engine: val as ContainerEngine })
            }
            options={[
              { value: "docker", label: "Docker" },
              { value: "podman", label: "Podman" },
            ]}
            className="w-[140px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
          />
        }
      />

      <SettingsRow
        label="Default image"
        control={
          <input
            type="text"
            aria-label="Default container image"
            defaultValue={cfg.defaultImage}
            key={cfg.defaultImage}
            disabled={saving}
            onBlur={(e) => {
              const v = e.target.value.trim();
              if (v && v !== cfg.defaultImage) {
                onUpdate({ ...cfg, defaultImage: v });
              }
            }}
            className="h-8 w-[190px] rounded-lg border border-border-subtle bg-surface-recessed px-2.5 text-right font-mono text-xs text-primary outline-none focus:border-border-strong disabled:opacity-50"
          />
        }
      />

      <SettingsRow
        label="Network isolation"
        control={
          <Select
            ariaLabel="Network isolation"
            size="sm"
            align="right"
            value={cfg.networkMode}
            disabled={saving}
            onChange={(val) =>
              onUpdate({ ...cfg, networkMode: val as SandboxNetworkMode })
            }
            options={[
              { value: "none", label: "No network", dot: "mint" },
              { value: "bridge", label: "Bridge", dot: "amber" },
            ]}
            className="w-[150px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
          />
        }
      />

      <SettingsRow
        label="Memory limit"
        control={
          <SettingsNumberStepper
            ariaLabel="Memory limit in MiB"
            min={256}
            max={65536}
            step={256}
            suffix="MiB"
            disabled={saving}
            value={cfg.memoryLimitMb}
            onChange={(next) => onUpdate({ ...cfg, memoryLimitMb: next })}
          />
        }
      />

      <SettingsRow
        label="CPU cores cap"
        control={
          <SettingsNumberStepper
            ariaLabel="CPU cores cap"
            min={0.25}
            max={32}
            step={0.25}
            disabled={saving}
            value={cfg.cpuLimit}
            onChange={(next) => onUpdate({ ...cfg, cpuLimit: next })}
          />
        }
      />

      <SettingsRow
        label="Read-only rootfs"
        description="Mount the container root filesystem read-only."
        control={
          <Switch
            checked={cfg.readOnlyRootfs}
            disabled={saving}
            label="Read-only rootfs"
            hideLabel
            onChange={(next) => onUpdate({ ...cfg, readOnlyRootfs: next })}
          />
        }
      />
    </SettingsGroup>
  );
}
