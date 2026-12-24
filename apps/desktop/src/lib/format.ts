import { redactSecrets } from "./redact";
import type { ModelPingResult, QuietHoursConfig } from "../types/settings";

export function formatUsd(amount: number, digits = amount > 0 && amount < 0.01 ? 4 : 2) {
  return `$${amount.toFixed(digits)}`;
}

export function budgetPercentage(spent: number, cap: number | null) {
  return cap && cap > 0 ? Math.min(1, Math.max(0, spent / cap)) * 100 : 0;
}

export function formatRelativeTime(unixSeconds: number, now = Date.now()) {
  const seconds = (unixSeconds * 1000 - now) / 1000;
  const formatter = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });
  for (const [unit, size] of [["day", 86400], ["hour", 3600], ["minute", 60]] as const) {
    if (Math.abs(seconds) >= size) return formatter.format(Math.round(seconds / size), unit);
  }
  return formatter.format(Math.round(seconds), "second");
}

export function formatQuietHours({ start, end }: Pick<QuietHoursConfig, "start" | "end">) {
  return `${start}–${end}`;
}

export function formatUnix(ts: number | null, fallback = "—"): string {
  if (!ts) return fallback;
  return new Date(ts * 1000).toLocaleString();
}

export function greetingForHour(hour: number): string {
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

const HOME_PATH_PREFIX = /^(?:\/(?:Users|home)\/[^/]+|[a-z]:[\\/]Users[\\/][^\\/]+)(?=[\\/]|$)/i;

const EMBEDDED_HOME_PATH =
  /(?:\/(?:Users|home)\/[^/\s"'`<>()]+(?=\/|$|\s|["'`<>().,;:])|[A-Za-z]:[\\/]Users[\\/][^\\/\s"'`<>()]+(?=[\\/]|$|\s|["'`<>().,;:]))/g;

export function collapseHomePath(path: string): string {
  const collapsed = path.replace(HOME_PATH_PREFIX, "~");
  return collapsed === path ? path : collapsed.replace(/\\/g, "/");
}

export function collapseEmbeddedHomePaths(text: string): string {
  return text.replace(EMBEDDED_HOME_PATH, "~");
}

export function formatArtifactPath(path: string): string {
  const collapsed = collapseHomePath(redactSecrets(path.trim()));
  if (!collapsed.startsWith("~/")) return collapsed;
  const segments = collapsed.slice(2).split("/").filter(Boolean);
  return segments.length > 4 ? `~/.../${segments.slice(-3).join("/")}` : collapsed;
}

export function formatPingTitle(result: ModelPingResult): string {
  const parts = [`${result.probeKind} · ${result.latencyMs}ms`];
  if (result.detail) parts.push(result.detail);
  if (result.inputTokens !== null || result.outputTokens !== null) {
    parts.push(`${result.inputTokens ?? 0} in / ${result.outputTokens ?? 0} out tok`);
  }
  return parts.join(" · ");
}

export function formatWorkspaceDate(date: Date, monthWidth: "short" | "long" = "short", timeZone?: string): string {
  return new Intl.DateTimeFormat("en-US", {
    weekday: "long",
    month: monthWidth,
    day: "numeric",
    timeZone,
  }).format(date);
}
