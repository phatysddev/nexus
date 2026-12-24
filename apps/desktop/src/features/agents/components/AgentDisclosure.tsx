import { useRef, type ReactNode } from "react";

export function AgentDisclosure({ label, trigger, className, children }: {
  label: string;
  trigger: ReactNode;
  className: string;
  children: (close: () => void) => ReactNode;
}) {
  const disclosure = useRef<HTMLDetailsElement>(null);
  const summary = useRef<HTMLElement>(null);

  function close(restoreFocus = true) {
    if (disclosure.current) disclosure.current.open = false;
    if (restoreFocus) summary.current?.focus();
  }

  return (
    <details ref={disclosure} className="relative shrink-0"
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) close(false);
      }}
      onKeyDown={(event) => {
        if (event.key !== "Escape" || !disclosure.current?.open) return;
        event.preventDefault();
        event.stopPropagation();
        close();
      }}>
      <summary ref={summary} aria-label={label} title={label}
        className="flex min-h-8 cursor-pointer list-none items-center justify-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary [&::-webkit-details-marker]:hidden">
        {trigger}
      </summary>
      <div
        // WebKit can blur the summary before dispatching an action button's click.
        onMouseDown={(event) => {
          if (event.button === 0 && event.target instanceof Element && event.target.closest("button")) {
            event.preventDefault();
          }
        }}
        className={`absolute right-0 z-30 mt-1.5 rounded-xl border border-border-subtle bg-surface-elevated shadow-[var(--shadow-popover)] ${className}`}
      >
        {children(close)}
      </div>
    </details>
  );
}
