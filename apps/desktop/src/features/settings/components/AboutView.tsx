import { useEffect, useState } from "react";
import { Card, StatusPill } from "../../../components/ui";
import type { SystemInfo } from "../../../types";
import { getSystemInfo, isTauriRuntime } from "../api";
import { type SettingsModel } from "../hooks/useSettings";

export function AboutView({ model }: { model: SettingsModel }) {
  const { coreVersion } = model;
  const [info, setInfo] = useState<SystemInfo | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void getSystemInfo().then(setInfo).catch(() => {});
  }, []);

  const version = info?.appVersion ?? coreVersion ?? "0.3.0";

  return (
    <Card>
      <div className="flex items-center justify-between gap-3">
        <div>
          <h2 className="text-sm font-medium text-primary">NEXUS</h2>
          <p className="mt-1 text-[13px] text-secondary">
            Personal AI Operating System &amp; Universal Agent Control Plane
          </p>
        </div>
        <StatusPill tone="mint" label={`v${version}`} />
      </div>

      <dl className="mt-4 grid grid-cols-2 gap-3 border-t border-border-subtle pt-4 text-[13px] sm:grid-cols-3">
        <div>
          <dt className="text-xs text-muted">Shell</dt>
          <dd className="mt-0.5 text-primary">
            Tauri {info?.tauriVersion ?? "2"}
          </dd>
        </div>
        <div>
          <dt className="text-xs text-muted">Platform / Arch</dt>
          <dd className="mt-0.5 font-mono text-primary">
            {info ? `${info.os} · ${info.arch}` : "Desktop"}
          </dd>
        </div>
        <div>
          <dt className="text-xs text-muted">Core Backend</dt>
          <dd className="mt-0.5 text-primary">Rust (nexus-core) + Tokio</dd>
        </div>
        <div>
          <dt className="text-xs text-muted">Frontend</dt>
          <dd className="mt-0.5 text-primary">
            React + TypeScript + Tailwind CSS
          </dd>
        </div>
        <div>
          <dt className="text-xs text-muted">Local Axum Bridge</dt>
          <dd className="mt-0.5 font-mono text-mint">
            {info?.bridgeAddr
              ? `http://${info.bridgeAddr}`
              : info?.bridgeEnabled
                ? "Starting"
                : "Disabled"}
          </dd>
        </div>
        <div>
          <dt className="text-xs text-muted">License</dt>
          <dd className="mt-0.5 text-primary">MIT · Open Source</dd>
        </div>
      </dl>

      <div className="mt-4 flex flex-wrap gap-3 border-t border-border-subtle pt-3 text-xs text-secondary">
        <span>Documentation: <code className="font-mono text-primary">README.md</code></span>
        <span>License: <code className="font-mono text-primary">LICENSE (MIT)</code></span>
        <span>Contributing: <code className="font-mono text-primary">CONTRIBUTING.md</code></span>
      </div>
    </Card>
  );
}
