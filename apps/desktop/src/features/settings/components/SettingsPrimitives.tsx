import { Minus, Plus } from "lucide-react";
import { useEffect, useState, type KeyboardEvent, type ReactNode } from "react";

export function SettingsPageHeader({
  title,
  description,
  action,
  className = "",
}: {
  title: string;
  description?: string;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <header className={`mb-8 flex flex-wrap items-start justify-between gap-4 ${className}`}>
      <div className="min-w-0">
        <h1 className="text-[22px] font-semibold tracking-tight text-primary">
          {title}
        </h1>
        {description && (
          <p className="mt-1 text-[13px] text-secondary">{description}</p>
        )}
      </div>
      {action && (
        <div className="flex shrink-0 items-center gap-3 pt-1">{action}</div>
      )}
    </header>
  );
}

export function SettingsGroup({
  title,
  description,
  action,
  children,
  className = "",
  divided = true,
  danger = false,
}: {
  title?: string;
  description?: string;
  action?: ReactNode;
  children: ReactNode;
  className?: string;
  divided?: boolean;
  danger?: boolean;
}) {
  return (
    <section className={className}>
      {(title || description || action) && (
        <div className="mb-2 flex flex-wrap items-end justify-between gap-2">
          <div className="min-w-0">
            {title && (
              <h2
                className={`text-xs font-medium ${
                  danger ? "text-danger" : "text-muted"
                }`}
              >
                {title}
              </h2>
            )}
            {description && (
              <p className="mt-0.5 text-xs text-muted">{description}</p>
            )}
          </div>
          {action && <div className="flex shrink-0 items-center gap-2">{action}</div>}
        </div>
      )}
      <div
        className={`border-t ${
          danger ? "border-danger/30" : "border-border-subtle"
        } ${divided ? "divide-y divide-border-subtle" : ""}`}
      >
        {children}
      </div>
    </section>
  );
}

export function SettingsRow({
  label,
  description,
  meta,
  control,
  children,
  className = "",
  align = "center",
}: {
  label: ReactNode;
  description?: ReactNode;
  meta?: ReactNode;
  control?: ReactNode;
  children?: ReactNode;
  className?: string;
  align?: "center" | "start";
}) {
  return (
    <div className={`py-3.5 ${className}`}>
      <div
        className={`flex flex-wrap justify-between gap-4 ${
          align === "start" ? "items-start" : "items-center"
        }`}
      >
        <div className="min-w-0 flex-1">
          <div className="text-[13.5px] font-medium text-primary">{label}</div>
          {description && (
            <div className="mt-0.5 text-xs text-muted">{description}</div>
          )}
          {meta && <div className="mt-1">{meta}</div>}
        </div>
        {control && (
          <div className="flex shrink-0 items-center gap-2">{control}</div>
        )}
      </div>
      {children}
    </div>
  );
}

function decimalsForStep(step: number): number {
  const text = String(step);
  const dot = text.indexOf(".");
  return dot === -1 ? 0 : text.length - dot - 1;
}

function clampToStep(raw: number, min: number, max: number, step: number): number {
  const clamped = Math.min(max, Math.max(min, raw));
  const precision = decimalsForStep(step);
  if (precision === 0) {
    return Math.min(max, Math.max(min, Math.round(clamped / step) * step));
  }
  const factor = 10 ** precision;
  return Math.min(max, Math.max(min, Math.round(clamped * factor) / factor));
}

export function SettingsNumberStepper({
  id,
  ariaLabel,
  value,
  min,
  max,
  step = 1,
  suffix,
  disabled = false,
  onChange,
  className = "",
}: {
  id?: string;
  ariaLabel: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  suffix?: string;
  disabled?: boolean;
  onChange: (value: number) => void;
  className?: string;
}) {
  const safeValue = Number.isFinite(value) ? value : min;
  const precision = decimalsForStep(step);
  const format = (num: number) => (precision > 0 ? String(Number(num.toFixed(precision))) : String(num));

  const [draft, setDraft] = useState(() => format(safeValue));

  useEffect(() => {
    setDraft(format(safeValue));
  }, [safeValue, precision]);

  function commit(nextRaw: string) {
    const parsed = Number.parseFloat(nextRaw);
    if (!Number.isFinite(parsed)) {
      setDraft(format(safeValue));
      return;
    }
    const next = clampToStep(parsed, min, max, step);
    setDraft(format(next));
    if (next !== value) onChange(next);
  }

  function nudge(direction: -1 | 1) {
    if (disabled) return;
    const next = clampToStep(safeValue + direction * step, min, max, step);
    setDraft(format(next));
    if (next !== value) onChange(next);
  }

  function handleKeyDown(event: KeyboardEvent<HTMLInputElement>) {
    if (event.key === "ArrowUp") {
      event.preventDefault();
      nudge(1);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      nudge(-1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      commit(draft);
      event.currentTarget.blur();
    } else if (event.key === "Escape") {
      setDraft(format(safeValue));
      event.currentTarget.blur();
    }
  }

  const atMin = safeValue <= min;
  const atMax = safeValue >= max;

  return (
    <div
      className={`inline-flex h-8 shrink-0 items-center overflow-hidden rounded-lg border border-border-subtle bg-surface-recessed transition-colors focus-within:border-border-strong ${
        disabled ? "opacity-50" : ""
      } ${className}`}
    >
      <button
        type="button"
        disabled={disabled || atMin}
        aria-label={`Decrease ${ariaLabel}`}
        onClick={() => nudge(-1)}
        className="flex h-full w-7 shrink-0 items-center justify-center text-muted transition-colors hover:bg-surface-elevated/70 hover:text-primary disabled:cursor-not-allowed disabled:opacity-35"
      >
        <Minus className="h-3 w-3" strokeWidth={1.75} />
      </button>

      <div className="flex h-full min-w-0 items-center justify-center border-x border-border-subtle px-2">
        <input
          id={id}
          type="text"
          inputMode={precision > 0 ? "decimal" : "numeric"}
          aria-label={ariaLabel}
          disabled={disabled}
          value={draft}
          onChange={(event) => {
            const pattern = precision > 0 ? /[^0-9.-]/g : /[^0-9-]/g;
            setDraft(event.target.value.replace(pattern, ""));
          }}
          onBlur={() => commit(draft)}
          onKeyDown={handleKeyDown}
          className="w-12 bg-transparent text-center font-mono text-xs tabular-nums text-primary outline-none disabled:cursor-not-allowed"
        />
        {suffix && (
          <span className="ml-1 shrink-0 font-mono text-[11px] text-muted">
            {suffix}
          </span>
        )}
      </div>

      <button
        type="button"
        disabled={disabled || atMax}
        aria-label={`Increase ${ariaLabel}`}
        onClick={() => nudge(1)}
        className="flex h-full w-7 shrink-0 items-center justify-center text-muted transition-colors hover:bg-surface-elevated/70 hover:text-primary disabled:cursor-not-allowed disabled:opacity-35"
      >
        <Plus className="h-3 w-3" strokeWidth={1.75} />
      </button>
    </div>
  );
}
