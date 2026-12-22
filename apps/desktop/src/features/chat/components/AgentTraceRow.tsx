import { Children, type ReactNode } from "react";

export const traceLinkClass =
  "rounded-sm underline decoration-border-strong underline-offset-2 transition-colors hover:text-primary focus-visible:outline-2 focus-visible:outline-mint";

export function TraceRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[64px_minmax(0,1fr)] items-baseline gap-x-3">
      <dt className="text-muted">{label}</dt>
      <dd className="min-w-0">{children}</dd>
    </div>
  );
}

export function TraceItems({ children }: { children: ReactNode }) {
  return (
    <div className="flex min-w-0 flex-wrap items-baseline gap-x-1.5 text-muted">
      {Children.toArray(children).map((child, index) => (
        <span key={index} className="inline-flex min-w-0 max-w-full items-baseline gap-1.5">
          {index > 0 && <span aria-hidden="true">·</span>}
          <span className="min-w-0 wrap-anywhere">{child}</span>
        </span>
      ))}
    </div>
  );
}
