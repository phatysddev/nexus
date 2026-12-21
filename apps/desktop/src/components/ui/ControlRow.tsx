import type { ReactNode } from "react";

export interface ControlRowProps {
  label: ReactNode;
  description?: string;
  indicator?: ReactNode;
  children: ReactNode;
  className?: string;
  compact?: boolean;
}

export function ControlRow({
  label,
  description,
  indicator,
  children,
  className = "",
  compact = false,
}: ControlRowProps) {
  return (
    <div
      className={`flex items-center justify-between gap-3 ${
        compact ? "py-1" : "px-4 py-3"
      } ${className}`}
    >
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1.5 text-xs font-medium text-primary">
          <span className="truncate">{label}</span>
          {indicator}
        </div>
        {description && (
          <p className="mt-0.5 text-[11px] leading-snug text-muted">
            {description}
          </p>
        )}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}
