import type { ReactNode } from "react";

interface InspectorPanelProps {
  title?: string;
  subtitle?: string;
  headerActions?: ReactNode;
  footer?: ReactNode;
  children: ReactNode;
  className?: string;
}

export function InspectorPanel({
  title,
  subtitle,
  headerActions,
  footer,
  children,
  className = "",
}: InspectorPanelProps) {
  return (
    <aside
      className={`flex w-[340px] shrink-0 flex-col overflow-hidden border-l border-border-subtle bg-surface ${className}`}
    >
      {(title || subtitle || headerActions) && (
        <div className="flex items-start justify-between gap-3 border-b border-border-subtle px-5 py-4">
          <div className="min-w-0">
            {title && (
              <h2 className="truncate text-sm font-medium text-primary">
                {title}
              </h2>
            )}
            {subtitle && (
              <p className="mt-0.5 truncate text-xs text-secondary">
                {subtitle}
              </p>
            )}
          </div>
          {headerActions && <div className="shrink-0">{headerActions}</div>}
        </div>
      )}

      <div className="flex-1 overflow-y-auto px-5 py-4">{children}</div>

      {footer && (
        <div className="border-t border-border-subtle px-5 py-3.5">
          {footer}
        </div>
      )}
    </aside>
  );
}
