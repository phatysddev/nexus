export function TimelineTime({ timestamp }: { timestamp: number }) {
  const date = new Date(timestamp);
  if (timestamp <= 0 || !Number.isFinite(date.getTime())) return null;
  const now = new Date();
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const yesterday = new Date(today);
  yesterday.setDate(yesterday.getDate() - 1);
  const label = date >= today
    ? `Today, ${date.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`
    : date >= yesterday
      ? "Yesterday"
      : date.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  return <div className="text-center text-[11px] text-muted">{label}</div>;
}
