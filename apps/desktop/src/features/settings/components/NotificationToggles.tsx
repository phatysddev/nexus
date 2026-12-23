import { Switch } from "../../../components/ui";
import type { NotificationsConfig } from "../../../types";
import type { NotificationsModel } from "../hooks/useNotifications";

type NotificationFlag = Exclude<keyof NotificationsConfig, "quietHours">;

interface NotificationTogglesProps {
  model: Pick<NotificationsModel, "cfg" | "patchConfig">;
  rows: [field: NotificationFlag, title: string, hint: string][];
}

export function NotificationToggles({ model, rows }: NotificationTogglesProps) {
  const { cfg, patchConfig } = model;
  return (
    <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
      {rows.map(([field, title, hint]) => (
        <div
          key={field}
          className="flex items-center justify-between gap-4 px-4 py-3"
        >
          <div>
            <div className="text-[13px] font-medium text-primary">{title}</div>
            <div className="text-xs text-secondary">{hint}</div>
          </div>
          <Switch
            label={title}
            hideLabel
            checked={cfg[field]}
            onChange={(val) =>
              patchConfig((prev) => ({ ...prev, [field]: val }))
            }
          />
        </div>
      ))}
    </div>
  );
}
