import { useEffect, useState } from "react";
import { ExternalLink } from "lucide-react";
import { Card, NexusLogo, StatusPill } from "../../../components/ui";
import { APP_VERSION } from "../../../lib/version";
import type { SystemInfo } from "../../../types";
import { getSystemInfo, isTauriRuntime, openExternalUrl } from "../api";
import { type SettingsModel } from "../hooks/useSettings";
import { UpdatesCard } from "./UpdatesCard";

const RESOURCES = [
  {
    label: "Documentation",
    url: "https://github.com/nexus-ai-os/nexus#readme",
  },
  {
    label: "Release notes",
    url: "https://github.com/nexus-ai-os/nexus/releases",
  },
  {
    label: "Report an issue",
    url: "https://github.com/nexus-ai-os/nexus/issues",
  },
  {
    label: "Open-source licenses",
    url: "https://github.com/nexus-ai-os/nexus/blob/main/LICENSE",
  },
];

export function AboutView({ model }: { model: SettingsModel }) {
  const { coreVersion } = model;
  const [info, setInfo] = useState<SystemInfo | null>(null);
  const [linkError, setLinkError] = useState<string | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void getSystemInfo().then(setInfo).catch(() => {});
  }, []);

  const version = info?.appVersion ?? coreVersion ?? APP_VERSION;

  async function handleOpenResource(url: string) {
    if (!isTauriRuntime()) return;
    setLinkError(null);
    try {
      await openExternalUrl(url);
    } catch (e) {
      setLinkError(String(e));
    }
  }

  return (
    <div className="space-y-5">
      <Card>
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-3">
            <NexusLogo size={40} variant="badge" />
            <div>
              <h2 className="text-sm font-medium text-primary">NEXUS</h2>
              <p className="mt-1 text-[13px] text-secondary">
                Personal AI Operating System &amp; Universal Agent Control Plane
              </p>
            </div>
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
      </Card>

      <UpdatesCard />

      <Card variant="form">
        <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          Resources
        </div>
        {linkError && (
          <p className="text-xs text-danger">{linkError}</p>
        )}
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
          {RESOURCES.map((item) => (
            <button
              key={item.label}
              type="button"
              onClick={() => void handleOpenResource(item.url)}
              className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-left text-xs font-medium text-primary transition-colors hover:border-border-strong hover:bg-surface-elevated"
            >
              <span>{item.label}</span>
              <ExternalLink className="h-3.5 w-3.5 text-muted" strokeWidth={1.75} />
            </button>
          ))}
        </div>
      </Card>
    </div>
  );
}
