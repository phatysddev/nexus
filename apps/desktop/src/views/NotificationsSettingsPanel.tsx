import { useCallback, useEffect, useState } from "react";
import { Bell, Moon, Send, ShieldAlert } from "lucide-react";
import {
  type NotificationsConfig,
  type NotificationTestResult,
  getNotificationsConfig,
  isTauriRuntime,
  sendTestNotification,
  updateNotificationsConfig,
} from "../lib/nexus";
import { StatusPill, ToggleSwitch } from "../components/ui";

const DEFAULT_NOTIFICATIONS: NotificationsConfig = {
  desktopEnabled: true,
  inAppEnabled: true,
  hideSensitivePreviews: true,
  agentCompleted: true,
  agentFailed: true,
  approvalRequired: true,
  runtimeDisconnected: true,
  taskReminders: true,
  scheduledDigest: true,
  quietHours: {
    enabled: true,
    start: "23:00",
    end: "07:00",
    urgentOverride: true,
  },
};

export function NotificationsSettingsPanel() {
  const inTauri = isTauriRuntime();
  const [cfg, setCfg] = useState<NotificationsConfig>(DEFAULT_NOTIFICATIONS);
  const [loading, setLoading] = useState(inTauri);
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<NotificationTestResult | null>(
    null,
  );
  const [saveNotice, setSaveNotice] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const loadConfig = useCallback(async () => {
    if (!inTauri) {
      setLoading(false);
      return;
    }
    setLoading(true);
    try {
      setCfg(await getNotificationsConfig());
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void loadConfig();
  }, [loadConfig]);

  async function savePatch(next: NotificationsConfig) {
    setCfg(next);
    setSaveNotice(null);
    setError(null);
    if (!inTauri) return;
    setSaving(true);
    try {
      const persisted = await updateNotificationsConfig(next);
      setCfg(persisted);
      setSaveNotice("Saved to config.jsonc");
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleSendTest() {
    setError(null);
    if (!inTauri) {
      setTestResult({
        delivered: false,
        suppressedByQuietHours: false,
        message: "OS notifications require the Tauri desktop runtime.",
      });
      return;
    }
    setTesting(true);
    try {
      setTestResult(await sendTestNotification());
    } catch (e) {
      setError(String(e));
    } finally {
      setTesting(false);
    }
  }

  return (
    <div className="space-y-5">
      {error && (
        <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
          {error}
        </div>
      )}

      {/* 1. Notification Delivery */}
      <section className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <Bell className="h-4 w-4 text-mint" strokeWidth={1.75} />
            <div>
              <h2 className="text-sm font-medium text-primary">
                Notification Delivery
              </h2>
              <p className="text-xs text-secondary">
                Control native OS alerts via{" "}
                <code className="font-mono text-primary">
                  tauri-plugin-notification
                </code>
                .
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            {saveNotice && <StatusPill tone="mint" label={saveNotice} />}
            <button
              type="button"
              onClick={() => void handleSendTest()}
              disabled={testing || loading}
              className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
            >
              <Send className="h-3.5 w-3.5 text-mint" strokeWidth={1.75} />
              <span>{testing ? "Sending…" : "Send test notification"}</span>
            </button>
          </div>
        </div>

        {testResult && (
          <div
            className={`rounded-lg border px-3 py-2 font-mono text-[11px] ${
              testResult.delivered
                ? "border-mint/30 bg-mint-bg text-mint"
                : "border-amber/30 bg-amber-bg text-amber"
            }`}
          >
            {testResult.message}
          </div>
        )}

        <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
          {(
            [
              [
                "desktopEnabled",
                "Desktop OS notifications",
                "Dispatch native macOS / Linux / Windows notifications for proactive events.",
              ],
              [
                "inAppEnabled",
                "In-app activity alerts",
                "Show status badges and banners inside Overview and Chat.",
              ],
              [
                "hideSensitivePreviews",
                "Hide sensitive previews",
                "Omit receipt amounts, email subjects, and paths from OS notification banners.",
              ],
            ] as const
          ).map(([field, title, hint]) => (
            <div
              key={field}
              className="flex items-center justify-between gap-4 px-4 py-3"
            >
              <div>
                <div className="text-[13px] font-medium text-primary">
                  {title}
                </div>
                <div className="text-xs text-secondary">{hint}</div>
              </div>
              <ToggleSwitch
                checked={cfg[field]}
                disabled={saving}
                onChange={(val) => void savePatch({ ...cfg, [field]: val })}
              />
            </div>
          ))}
        </div>
      </section>

      {/* 2. Agent Activity */}
      <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-5">
        <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          Agent Activity
        </div>
        <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
          {(
            [
              [
                "agentCompleted",
                "Agent completed",
                "Notify when a proactive or background agent finishes its run.",
              ],
              [
                "agentFailed",
                "Agent failed",
                "Notify immediately when an agent run hits an error or budget limit.",
              ],
              [
                "approvalRequired",
                "Approval required",
                "Notify when Governed Autonomy pauses an Ask-policy action.",
              ],
              [
                "runtimeDisconnected",
                "Runtime disconnected",
                "Warn if the local runtime or an MCP stdio bridge disconnects.",
              ],
            ] as const
          ).map(([field, title, hint]) => (
            <div
              key={field}
              className="flex items-center justify-between gap-4 px-4 py-3"
            >
              <div>
                <div className="text-[13px] font-medium text-primary">
                  {title}
                </div>
                <div className="text-xs text-secondary">{hint}</div>
              </div>
              <ToggleSwitch
                checked={cfg[field]}
                disabled={saving}
                onChange={(val) => void savePatch({ ...cfg, [field]: val })}
              />
            </div>
          ))}
        </div>
      </section>

      {/* 3. Tasks & Reminders */}
      <section className="space-y-3 rounded-xl border border-border-subtle bg-surface p-5">
        <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
          Tasks &amp; Reminders
        </div>
        <div className="divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-canvas">
          {(
            [
              [
                "taskReminders",
                "Task reminders",
                "Proactive reminders for upcoming renewals and due tasks.",
              ],
              [
                "scheduledDigest",
                "Scheduled digest",
                "Periodic summary after recurring cron schedules complete.",
              ],
            ] as const
          ).map(([field, title, hint]) => (
            <div
              key={field}
              className="flex items-center justify-between gap-4 px-4 py-3"
            >
              <div>
                <div className="text-[13px] font-medium text-primary">
                  {title}
                </div>
                <div className="text-xs text-secondary">{hint}</div>
              </div>
              <ToggleSwitch
                checked={cfg[field]}
                disabled={saving}
                onChange={(val) => void savePatch({ ...cfg, [field]: val })}
              />
            </div>
          ))}
        </div>
      </section>

      {/* 4. Quiet Hours */}
      <section className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <Moon className="h-4 w-4 text-mint" strokeWidth={1.75} />
            <div>
              <h2 className="text-sm font-medium text-primary">Quiet Hours</h2>
              <p className="text-xs text-secondary">
                Silence routine notifications during rest hours (default
                23:00–07:00).
              </p>
            </div>
          </div>
          <ToggleSwitch
            checked={cfg.quietHours.enabled}
            disabled={saving}
            onChange={(enabled) =>
              void savePatch({
                ...cfg,
                quietHours: { ...cfg.quietHours, enabled },
              })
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
          <ToggleSwitch
            checked={cfg.quietHours.urgentOverride}
            disabled={!cfg.quietHours.enabled || saving}
            onChange={(urgentOverride) =>
              void savePatch({
                ...cfg,
                quietHours: { ...cfg.quietHours, urgentOverride },
              })
            }
          />
        </div>
      </section>
    </div>
  );
}
