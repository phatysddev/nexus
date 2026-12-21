import type { ReactNode } from "react";

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
  icon?: ReactNode;
  mono?: boolean;
  disabled?: boolean;
}

export interface SegmentedControlProps<T extends string> {
  value: T;
  onChange: (value: T) => void;
  options: Array<SegmentedOption<T>>;
  ariaLabel?: string;
  disabled?: boolean;
  className?: string;
}

export function SegmentedControl<T extends string>({
  value,
  onChange,
  options,
  ariaLabel,
  disabled = false,
  className = "",
}: SegmentedControlProps<T>) {
  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className={`grid auto-cols-fr grid-flow-col gap-0.5 rounded-lg border border-border-subtle bg-surface-recessed p-0.5 shadow-[inset_0_1px_2px_rgba(0,0,0,0.18)] ${
        disabled ? "opacity-50" : ""
      } ${className}`}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        const isDisabled = disabled || opt.disabled;
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={active}
            disabled={isDisabled}
            onClick={() => onChange(opt.value)}
            className={`inline-flex items-center justify-center gap-1.5 rounded-md border px-2 py-1.5 text-xs font-medium transition-all duration-150 ease-tactile focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-1 disabled:cursor-not-allowed ${
              opt.mono ? "font-mono" : ""
            } ${
              active
                ? "highlight-top border-border-strong/70 bg-surface-elevated text-primary shadow-xs"
                : "border-transparent text-secondary hover:text-primary"
            }`}
          >
            {opt.icon && (
              <span
                className={`shrink-0 ${active ? "text-mint" : "text-muted"}`}
              >
                {opt.icon}
              </span>
            )}
            <span className="truncate">{opt.label}</span>
          </button>
        );
      })}
    </div>
  );
}
