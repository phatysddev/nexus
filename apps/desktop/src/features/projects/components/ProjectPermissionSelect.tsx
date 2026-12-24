import { ChevronDown } from "lucide-react";
import type { ProjectPermissionMode } from "../../../types";
import { PERMISSION_META, PERMISSION_MODES } from "../permissionMeta";

export function ProjectPermissionSelect({ value, disabled, onChange }: {
  value: ProjectPermissionMode;
  disabled: boolean;
  onChange: (mode: ProjectPermissionMode) => Promise<void>;
}) {
  const permission = PERMISSION_META[value];

  return (
    <div className="border-t border-border-subtle p-1.5">
      <div className="flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5">
        <label htmlFor="project-permission-select" className="shrink-0 text-xs font-medium text-muted">
          Permission
        </label>
        <div className="relative min-w-0 flex-1">
          <select
            id="project-permission-select"
            aria-label="Permission level"
            title={permission.caution ?? permission.description}
            value={permission.value}
            disabled={disabled}
            onChange={(event) => void onChange(event.target.value as ProjectPermissionMode)}
            className="h-8 w-full appearance-none rounded-lg border border-border-subtle bg-surface-recessed pl-2 pr-6 text-xs text-primary hover:border-border-strong focus-visible:outline-2 focus-visible:outline-mint disabled:opacity-50"
          >
            {PERMISSION_MODES.map((mode) => (
              <option key={mode.value} value={mode.value} title={mode.caution ?? mode.description}>
                {mode.label}
              </option>
            ))}
          </select>
          <ChevronDown aria-hidden="true" className="pointer-events-none absolute right-1.5 top-2 size-4 text-muted" strokeWidth={1.75} />
        </div>
      </div>
    </div>
  );
}
