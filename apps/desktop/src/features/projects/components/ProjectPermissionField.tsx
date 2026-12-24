import type { ProjectPermissionMode } from "../../../types";
import { PERMISSION_MODES } from "../permissionMeta";

export function ProjectPermissionField({ value, disabled, onChange }: {
  value: ProjectPermissionMode;
  disabled: boolean;
  onChange: (value: ProjectPermissionMode) => void;
}) {
  return (
    <div>
      <div className="mb-1.5 block text-xs font-medium text-secondary">Permission level</div>
      <div role="radiogroup" aria-label="Permission level" className="space-y-2">
        {PERMISSION_MODES.map((mode) => {
          const Icon = mode.icon;
          const active = value === mode.value;
          return (
            <button
              key={mode.value}
              type="button"
              role="radio"
              aria-checked={active}
              disabled={disabled}
              onClick={() => onChange(mode.value)}
              className={`flex w-full items-start gap-3 rounded-xl border px-3 py-2.5 text-left transition-colors disabled:opacity-50 ${
                active
                  ? "border-mint/50 bg-mint-bg"
                  : "border-[var(--border-subtle)] bg-surface-recessed hover:border-border-strong"
              }`}
            >
              <Icon
                className={`mt-0.5 h-4 w-4 shrink-0 ${
                  active
                    ? "text-mint"
                    : mode.tone === "amber"
                      ? "text-amber"
                      : "text-muted"
                }`}
                strokeWidth={1.75}
              />
              <span className="min-w-0 flex-1">
                <span className="block text-xs font-medium text-primary">
                  {mode.label}
                </span>
                <span className="mt-0.5 block text-[11px] leading-relaxed text-secondary">
                  {mode.description}
                </span>
                {mode.caution && (
                  <span className="mt-1 block text-[11px] text-amber">
                    {mode.caution}
                  </span>
                )}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
