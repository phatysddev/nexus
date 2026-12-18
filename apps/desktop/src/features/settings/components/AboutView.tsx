import { Card, StatusPill } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";

export function AboutView({ model }: { model: SettingsModel }) {
  const { coreVersion } = model;
  return (
    <Card>
      <div className="flex items-center justify-between gap-3">
        <div>
          <h2 className="text-sm font-medium text-primary">NEXUS</h2>
          <p className="mt-1 text-[13px] text-secondary">
            Personal AI Operating System & Universal Agent Control Plane
          </p>
        </div>
        <StatusPill
          tone="mint"
          label={`v${coreVersion ?? "0.1.0"}`}
        />
      </div>
      <dl className="mt-4 grid grid-cols-2 gap-3 border-t border-border-subtle pt-4 text-[13px]">
        <div>
          <dt className="text-xs text-muted">Shell</dt>
          <dd className="mt-0.5 text-primary">Tauri 2</dd>
        </div>
        <div>
          <dt className="text-xs text-muted">Frontend</dt>
          <dd className="mt-0.5 text-primary">
            React + TypeScript + Tailwind CSS
          </dd>
        </div>
        <div>
          <dt className="text-xs text-muted">Core Backend</dt>
          <dd className="mt-0.5 text-primary">
            Rust (nexus-core) + Tokio
          </dd>
        </div>
        <div>
          <dt className="text-xs text-muted">License</dt>
          <dd className="mt-0.5 text-primary">MIT · Local-First</dd>
        </div>
      </dl>
    </Card>
  );
}
