import type { QuietHoursConfig } from "../types/settings";

export function formatUsd(amount: number, digits = amount > 0 && amount < 0.01 ? 4 : 2) {
  return `$${amount.toFixed(digits)}`;
}

export function formatThb(amount: number) {
  return amount.toFixed(2);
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

export function formatMemoryTime(ts: number): string {
  if (!ts) return "Unknown";
  return new Intl.DateTimeFormat("en-US", {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(ts * 1000));
}

export function greetingForHour(hour: number): string {
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}
