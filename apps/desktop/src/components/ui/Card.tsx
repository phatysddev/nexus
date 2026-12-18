import type { ReactNode } from "react";

const surfaces = {
  plain: "rounded-xl border border-border-subtle bg-surface p-5",
  compact: "space-y-3 rounded-xl border border-border-subtle bg-surface p-5",
  form: "space-y-4 rounded-xl border border-border-subtle bg-surface p-5",
  spacious: "space-y-5 rounded-xl border border-border-subtle bg-surface p-5",
  metric: "rounded-xl border border-border-subtle bg-surface p-4",
};

interface CardProps {
  as?: "section" | "div";
  variant?: keyof typeof surfaces;
  children: ReactNode;
}

export function Card({ as: Element = "div", variant = "plain", children }: CardProps) {
  return <Element className={surfaces[variant]}>{children}</Element>;
}
