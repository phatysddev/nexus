import type { ReactNode } from "react";

const surfaces = {
  plain: "highlight-top rounded-xl border border-border-subtle bg-surface p-5",
  compact: "highlight-top space-y-3 rounded-xl border border-border-subtle bg-surface p-5",
  form: "highlight-top space-y-4 rounded-xl border border-border-subtle bg-surface p-5",
  spacious: "highlight-top space-y-5 rounded-xl border border-border-subtle bg-surface p-5",
  metric: "highlight-top rounded-xl border border-border-subtle bg-surface p-4",
};

interface CardProps {
  as?: "section" | "div";
  variant?: keyof typeof surfaces;
  children: ReactNode;
}

export function Card({ as: Element = "div", variant = "plain", children }: CardProps) {
  return <Element className={surfaces[variant]}>{children}</Element>;
}
