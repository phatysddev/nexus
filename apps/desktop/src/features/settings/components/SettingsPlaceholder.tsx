import { findSettingsItem, type SettingsSection } from "../../../app/routes";
import { Card, StatusPill } from "../../../components/ui";

export function SettingsPlaceholder({ section }: { section: SettingsSection }) {
  const currentItem = findSettingsItem(section);
  return (
    <Card>
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-sm font-medium text-primary">
          {currentItem.label} Configuration
        </h2>
        <StatusPill tone="neutral" label="Shell ready" />
      </div>
      <p className="mt-2 text-[13px] text-secondary">
        Settings controls for {currentItem.label} will connect to{" "}
        <code className="font-mono text-primary">nexus-core</code>{" "}
        via Tauri IPC in upcoming milestones.
      </p>
    </Card>
  );
}
