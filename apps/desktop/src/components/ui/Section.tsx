import type { ReactNode } from "react";

export interface SectionProps {
  eyebrow?: string;
  action?: ReactNode;
  children: ReactNode;
  variant?: "card" | "bare";
  className?: string;
}

export function Section({
  eyebrow,
  action,
  children,
  variant = "card",
  className = "",
}: SectionProps) {
  return (
    <section className={`space-y-2 ${className}`}>
      {(eyebrow || action) && (
        <div className="flex items-center justify-between gap-2 px-0.5">
          {eyebrow ? (
            <h3 className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-muted">
              {eyebrow}
            </h3>
          ) : (
            <span />
          )}
          {action && <div className="shrink-0">{action}</div>}
        </div>
      )}
      {variant === "card" ? (
        <div className="highlight-top divide-y divide-border-subtle overflow-hidden rounded-xl border border-border-subtle bg-surface">
          {children}
        </div>
      ) : (
        <div className="space-y-2.5">{children}</div>
      )}
    </section>
  );
}
