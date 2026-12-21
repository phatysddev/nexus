import { Check, Minus } from "lucide-react";
import type { ReactNode } from "react";

export interface CheckboxProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  indeterminate?: boolean;
  label?: ReactNode;
  description?: string;
  disabled?: boolean;
  ariaLabel?: string;
  className?: string;
  id?: string;
}

export function Checkbox({
  checked,
  onChange,
  indeterminate = false,
  label,
  description,
  disabled = false,
  ariaLabel,
  className = "",
  id,
}: CheckboxProps) {
  const active = checked || indeterminate;

  return (
    <button
      id={id}
      type="button"
      role="checkbox"
      aria-checked={indeterminate ? "mixed" : checked}
      aria-label={ariaLabel}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`group inline-flex items-start gap-2.5 text-left transition-opacity focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:cursor-not-allowed disabled:opacity-50 ${
        description ? "" : "items-center"
      } ${className}`}
    >
      <span
        aria-hidden="true"
        className={`flex h-4 w-4 shrink-0 items-center justify-center rounded-[5px] border transition-all duration-150 ease-tactile ${
          description ? "mt-0.5" : ""
        } ${
          active
            ? "border-mint bg-mint text-mint-text shadow-[0_0_8px_var(--accent-mint-glow)]"
            : "border-border-subtle bg-surface-recessed shadow-[inset_0_1px_2px_rgba(0,0,0,0.22)] group-hover:border-mint/60"
        }`}
      >
        {indeterminate ? (
          <Minus className="h-3 w-3" strokeWidth={2.5} />
        ) : checked ? (
          <Check className="h-3 w-3" strokeWidth={2.5} />
        ) : null}
      </span>
      {(label || description) && (
        <span className="min-w-0 flex-1">
          {label && (
            <span className="block text-xs leading-snug text-primary">
              {label}
            </span>
          )}
          {description && (
            <span className="mt-0.5 block text-[11px] leading-snug text-muted">
              {description}
            </span>
          )}
        </span>
      )}
    </button>
  );
}
