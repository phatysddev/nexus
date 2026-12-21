export interface SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label?: string;
  hideLabel?: boolean;
  disabled?: boolean;
  className?: string;
  id?: string;
}

export function Switch({
  checked,
  onChange,
  label,
  hideLabel = false,
  disabled = false,
  className = "",
  id,
}: SwitchProps) {
  return (
    <button
      id={id}
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={`inline-flex shrink-0 items-center gap-2 rounded-full text-left transition-opacity focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:cursor-not-allowed disabled:opacity-50 ${className}`}
    >
      <span
        className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-[background-color,border-color,box-shadow] duration-150 ease-tactile ${
          checked
            ? "border-mint/45 bg-mint shadow-[0_0_12px_var(--accent-mint-glow)]"
            : "border-border-subtle bg-surface-recessed shadow-[inset_0_1px_2px_rgba(0,0,0,0.28)]"
        }`}
      >
        <span
          className={`inline-block h-3.5 w-3.5 rounded-full shadow-xs transition-[transform,background-color] duration-150 ease-tactile ${
            checked
              ? "translate-x-[18px] bg-mint-text"
              : "translate-x-[3px] bg-secondary"
          }`}
        />
      </span>
      {label && !hideLabel && (
        <span className="text-[13px] text-secondary">{label}</span>
      )}
    </button>
  );
}
