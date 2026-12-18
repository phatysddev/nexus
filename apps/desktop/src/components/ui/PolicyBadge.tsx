export type ActionPolicy = "allowed" | "ask" | "denied";

interface PolicyBadgeProps {
  policy: ActionPolicy;
  className?: string;
}

const POLICY_CONFIG: Record<
  ActionPolicy,
  { label: string; classes: string; dot: string }
> = {
  allowed: {
    label: "Allowed",
    classes: "bg-mint-bg text-mint",
    dot: "bg-mint",
  },
  ask: {
    label: "Ask",
    classes: "bg-amber-bg text-amber",
    dot: "bg-amber",
  },
  denied: {
    label: "Denied",
    classes: "bg-danger-bg text-danger",
    dot: "bg-danger",
  },
};

export function PolicyBadge({ policy, className = "" }: PolicyBadgeProps) {
  const cfg = POLICY_CONFIG[policy];

  return (
    <span
      className={`inline-flex items-center gap-1.5 rounded-full px-2 py-0.5 text-[11px] font-medium leading-4 whitespace-nowrap ${cfg.classes} ${className}`}
    >
      <span className={`h-1.5 w-1.5 rounded-full ${cfg.dot}`} />
      {cfg.label}
    </span>
  );
}
