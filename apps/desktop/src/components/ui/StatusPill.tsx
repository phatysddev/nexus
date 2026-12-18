export type StatusTone = "mint" | "amber" | "danger" | "neutral";

interface StatusPillProps {
  label: string;
  tone?: StatusTone;
  dot?: boolean;
  className?: string;
}

const TONE_STYLES: Record<StatusTone, { pill: string; dot: string }> = {
  mint: {
    pill: "bg-mint-bg text-mint border-transparent",
    dot: "bg-mint",
  },
  amber: {
    pill: "bg-amber-bg text-amber border-transparent",
    dot: "bg-amber",
  },
  danger: {
    pill: "bg-danger-bg text-danger border-transparent",
    dot: "bg-danger",
  },
  neutral: {
    pill: "bg-surface text-secondary border-border-subtle",
    dot: "bg-secondary",
  },
};

export function StatusPill({
  label,
  tone = "neutral",
  dot = false,
  className = "",
}: StatusPillProps) {
  const style = TONE_STYLES[tone];

  return (
    <span
      className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-medium leading-4 whitespace-nowrap ${style.pill} ${className}`}
    >
      {dot && <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${style.dot}`} />}
      <span>{label}</span>
    </span>
  );
}
