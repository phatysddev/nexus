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
      className={`inline-flex shrink-0 select-none items-center gap-2 rounded-full text-left [-webkit-tap-highlight-color:transparent] focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:cursor-not-allowed disabled:opacity-50 ${className}`}
    >
      <span
        className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors duration-150 ease-out motion-reduce:transition-none ${
          checked
            ? "border-mint/45 bg-mint"
            : "border-border-subtle bg-surface-recessed"
        }`}
      >
        <span
          className={`pointer-events-none inline-block h-3.5 w-3.5 rounded-full will-change-transform transition-transform duration-150 ease-out motion-reduce:transition-none ${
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
