import type { ReactNode } from "react";

export function Keycap({
  children,
  className = "",
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <kbd
      className={`inline-flex items-center justify-center rounded-md border border-border-subtle bg-surface-recessed px-1.5 py-0.5 font-mono text-[10px] font-medium leading-none text-muted ${className}`}
    >
      {children}
    </kbd>
  );
}
