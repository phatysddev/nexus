import type { ApprovalRecord } from "./approval";

export interface ScheduledJobView {
  id: string;
  label: string;
  agentId: string;
  cron: string;
  prompt: string;
  enabled: boolean;
  lastStatus: string | null;
  lastRunAt: number | null;
  lastSummary: string | null;
}

export interface ActivityRecord {
  id: number;
  ts: number;
  kind: string;
  agentId: string;
  title: string;
  detail: string;
  status: string;
}

export interface JobRunRecord {
  id: number;
  jobId: string;
  agentId: string;
  cron: string;
  status: string;
  summary: string;
  startedAt: number;
  finishedAt: number;
}

export interface CalendarEventView {
  id: string;
  title: string;
  start: string;
  end: string;
  calendar: string;
  location: string | null;
  attendees: string[];
  source: string;
  isMock?: boolean;
}

export interface OverviewSummary {
  tasksToday: number;
  agentsWorking: number;
  pendingApprovals: number;
  scheduledJobs: ScheduledJobView[];
  upcomingEvents: CalendarEventView[];
  recentActivity: ActivityRecord[];
  pendingApprovalItems: ApprovalRecord[];
}
