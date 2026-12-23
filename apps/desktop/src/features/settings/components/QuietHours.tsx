import { Moon, ShieldAlert } from "lucide-react";
import { Card, Switch } from "../../../components/ui";
import { formatQuietHours } from "../../../lib/format";
import { type NotificationsModel } from "../hooks/useNotifications";
import { BROWSER_PREVIEW_NOTIFICATIONS } from "../browserPreviewDefaults";

export function QuietHours({ model }: { model: NotificationsModel }) {
  const { cfg, saving, savePatch } = model;
  return (
    <Card as="section" variant="form">
      <div className="flex items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <Moon className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">Quiet Hours</h2>
            <p className="text-xs text-secondary">
              Silence routine notifications during rest hours (default{" "}
              {formatQuietHours(BROWSER_PREVIEW_NOTIFICATIONS.quietHours)}).
            </p>
          </div>
        </div>
        <Switch
          label="Enable quiet hours"
          hideLabel
          checked={cfg.quietHours.enabled}
          onChange={(enabled) =>
            model.patchConfig((prev) => ({
              ...prev,
              quietHours: { ...prev.quietHours, enabled },
            }))
          }
        />
      </div>

      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <div>
          <label className="block text-xs font-medium text-secondary">
            Start Time (24h)
          </label>
          <input
            type="time"
            value={cfg.quietHours.start}
            disabled={!cfg.quietHours.enabled || saving}
            onChange={(e) =>
              void savePatch({
                ...cfg,
                quietHours: { ...cfg.quietHours, start: e.target.value },
              })
            }
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none disabled:opacity-50"
          />
        </div>

        <div>
          <label className="block text-xs font-medium text-secondary">
            End Time (24h)
          </label>
          <input
            type="time"
            value={cfg.quietHours.end}
            disabled={!cfg.quietHours.enabled || saving}
            onChange={(e) =>
              void savePatch({
                ...cfg,
                quietHours: { ...cfg.quietHours, end: e.target.value },
              })
            }
            className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none disabled:opacity-50"
          />
        </div>
      </div>

      <div className="flex items-center justify-between gap-4 rounded-xl border border-border-subtle bg-canvas px-4 py-3">
        <div className="flex items-start gap-2.5">
          <ShieldAlert
            className="mt-0.5 h-4 w-4 shrink-0 text-amber"
            strokeWidth={1.75}
          />
          <div>
            <div className="text-[13px] font-medium text-primary">
              Urgent override
            </div>
            <div className="text-xs text-secondary">
              Still deliver critical failure and pending-approval alerts
              during Quiet Hours.
            </div>
          </div>
        </div>
        <Switch
          label="Urgent override"
          hideLabel
          checked={cfg.quietHours.urgentOverride}
          disabled={!cfg.quietHours.enabled}
          onChange={(urgentOverride) =>
            model.patchConfig((prev) => ({
              ...prev,
              quietHours: { ...prev.quietHours, urgentOverride },
            }))
          }
        />
      </div>
    </Card>
  );
}
