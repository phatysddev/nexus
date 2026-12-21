import { CalendarClock, Play } from "lucide-react";
import { Button, ControlRow, EmptyState, Section, SkeletonRows, StatusPill } from "../../../components/ui";
import { formatQuietHours, formatUnix } from "../../../lib/format";
import { redactSecrets } from "../../../lib/redact";
import { formatAgentDisplayName } from "../../chat/chat";
import { isTauriRuntime } from "../api";
import type { AgentsModel } from "../hooks/useAgents";
import { useAgentSchedules } from "../hooks/useAgentSchedules";
import { AgentIcon } from "./AgentIcon";
import { formatLabel } from "./AgentIdentity";

const weekdays = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

function describeCadence(cron: string) {
  const fields = cron.trim().split(/\s+/);
  const [second, minute, hour, date, month, weekday] = fields.length === 5 ? ["0", ...fields] : fields;
  if (month !== "*" || second !== "0" || (fields.length !== 5 && fields.length !== 6)) return "Custom cadence";
  if (minute === "*" && hour === "*" && date === "*" && weekday === "*") return "Every minute";
  if (hour === "*" && date === "*" && weekday === "*" && /^\*\/[1-9]\d?$/.test(minute)) {
    return `Every ${Number(minute.slice(2))} minutes`;
  }
  if (!/^\d{1,2}$/.test(minute) || Number(minute) > 59) return "Custom cadence";
  if (hour === "*" && date === "*" && weekday === "*") return `Hourly at :${minute.padStart(2, "0")}`;
  if (!/^\d{1,2}$/.test(hour) || Number(hour) > 23) return "Custom cadence";
  const time = `${hour.padStart(2, "0")}:${minute.padStart(2, "0")} UTC`;
  if (date === "*" && weekday === "*") return `Daily at ${time}`;
  if (date === "*" && /^[0-7]$/.test(weekday)) return `Every ${weekdays[Number(weekday) % 7]} at ${time}`;
  if (weekday === "*" && /^\d{1,2}$/.test(date) && Number(date) >= 1 && Number(date) <= 31) {
    return `Monthly on day ${Number(date)} at ${time}`;
  }
  return "Custom cadence";
}

export function AgentSchedules({ model }: { model: AgentsModel }) {
  const { jobs, quietHours, loadError, actionError, runningJobId, runNow, configure } = useAgentSchedules(model.refreshVersion);
  const inTauri = isTauriRuntime();

  return (
    <div className="space-y-5">
      <Section eyebrow="Proactive schedules" variant="bare">
        {!inTauri ? (
          <p className="text-[13px] text-secondary">Open the desktop app to view configured schedules.</p>
        ) : jobs === null ? (
          !loadError && <SkeletonRows rows={3} />
        ) : jobs.length === 0 ? (
          <EmptyState icon={CalendarClock} title="No scheduled agents yet"
            description="Agents can run automatically on a schedule. Approval gates still apply, and scheduled notifications respect Quiet Hours."
            action={{ label: "Configure schedules", onClick: () => void configure() }} />
        ) : (
          <ul className="divide-y divide-border-subtle rounded-xl bg-surface-recessed">
            {jobs.map((job) => {
              const agent = model.agents.find((item) => item.name === job.agentId);
              const name = formatAgentDisplayName(agent?.name ?? job.agentId);
              return (
                <li key={job.id} className="flex flex-wrap items-start justify-between gap-3 p-4">
                  <div className="flex min-w-0 flex-1 items-start gap-3">
                    <AgentIcon archetype={agent?.archetype ?? "native"} icon={agent?.icon} />
                    <div className="min-w-0 space-y-1">
                      <p className="text-sm font-semibold wrap-anywhere text-primary">{name}</p>
                      <p className="text-xs wrap-anywhere text-secondary">{redactSecrets(job.label)}</p>
                      <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-secondary">
                        {describeCadence(job.cron)}
                        <code className="rounded bg-surface px-1.5 py-0.5 text-[11px] wrap-anywhere text-muted">{redactSecrets(job.cron)}</code>
                      </p>
                      <p className="text-xs text-muted">
                        {job.lastRunAt ? `Last run ${formatUnix(job.lastRunAt)}` : "Never run"}
                        {job.lastStatus && ` · ${formatLabel(redactSecrets(job.lastStatus))}`}
                      </p>
                    </div>
                  </div>
                  <div className="ml-auto flex flex-wrap items-center gap-2">
                    <StatusPill dot tone={job.enabled ? "mint" : "neutral"} label={job.enabled ? "Enabled" : "Disabled"} />
                    <Button variant="compact" disabled={runningJobId !== null} aria-label={`Run ${job.label} now`}
                      onClick={() => void runNow(job.id)}>
                      <Play className="size-3" strokeWidth={1.75} /> {runningJobId === job.id ? "Running…" : "Run now"}
                    </Button>
                    <Button variant="compact" onClick={() => void configure()}>Configure</Button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
        {(loadError || actionError) && (
          <p role="alert" className="text-xs wrap-anywhere text-danger">{actionError || loadError}</p>
        )}
        {inTauri && jobs && (
          <p className="text-xs text-muted">
            Edit schedules in <code>config.jsonc</code> or agent frontmatter. Restart NEXUS to register changes.
          </p>
        )}
      </Section>
      <Section variant="bare" className="border-t border-border-subtle pt-3">
        <ControlRow compact label="Quiet Hours"
          description={quietHours?.enabled
            ? `${formatQuietHours(quietHours)} · Scheduled notifications respect Quiet Hours.`
            : quietHours ? "Off for scheduled notifications." : "Configured in notification settings."}>
          <Button variant="compact" onClick={() => model.onOpenSettings("notifications")}>Notification settings</Button>
        </ControlRow>
      </Section>
    </div>
  );
}
