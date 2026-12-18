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

export interface OverviewSummary {
  tasksToday: number;
  agentsWorking: number;
  pendingApprovals: number;
  scheduledJobs: ScheduledJobView[];
  recentActivity: ActivityRecord[];
  pendingApprovalItems: ApprovalRecord[];
}
