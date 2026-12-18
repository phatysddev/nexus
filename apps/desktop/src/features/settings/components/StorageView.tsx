import { FolderOpen } from "lucide-react";
import { Card } from "../../../components/ui";
import { type SettingsModel } from "../hooks/useSettings";

export function StorageView({ model }: { model: SettingsModel }) {
  const { providersStatus, inTauri, handleOpenConfigFolder } = model;
  return (
    <div className="space-y-4">
      <Card>
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div>
            <h2 className="text-sm font-medium text-primary">
              Local Data Directory
            </h2>
            <p className="mt-1.5 font-mono text-xs text-primary">
              {providersStatus?.configDir ?? "~/.config/nexus"}
            </p>
            <p className="mt-2 text-[13px] text-secondary">
              Holds{" "}
              <code className="font-mono text-primary">config.jsonc</code>
              , <code className="font-mono text-primary">auth.json</code>
              , <code className="font-mono text-primary">brain/</code>,{" "}
              <code className="font-mono text-primary">agents/</code>,{" "}
              <code className="font-mono text-primary">artifacts/</code>
              , and{" "}
              <code className="font-mono text-primary">nexus.db</code>.
            </p>
          </div>

          <button
            type="button"
            onClick={() => void handleOpenConfigFolder()}
            disabled={!inTauri}
            className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
          >
            <FolderOpen className="h-3.5 w-3.5" strokeWidth={1.75} />
            Open folder
          </button>
        </div>
      </Card>
    </div>
  );
}
