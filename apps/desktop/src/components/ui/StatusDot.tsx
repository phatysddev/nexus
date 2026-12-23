import type { StatusTone } from "./StatusPill";

const toneClasses: Record<StatusTone | "muted", string> = {
  mint: "bg-mint",
  amber: "bg-amber",
  danger: "bg-danger",
  neutral: "bg-secondary",
  muted: "bg-muted",
};

export function StatusDot({ tone, label, className = "" }: {
  tone: StatusTone | "muted";
  label?: string;
  className?: string;
}) {
  return <span role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : true} className={`size-1.5 rounded-full ${toneClasses[tone]} ${className}`} />;
}
