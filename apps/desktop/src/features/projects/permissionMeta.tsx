import type { LucideIcon } from "lucide-react";
import { ShieldCheck, Sparkles, Zap } from "lucide-react";
import type { SelectOption } from "../../components/ui";
import type { ProjectPermissionMode } from "../../types";

export interface PermissionMeta {
  value: ProjectPermissionMode;
  label: string;
  shortLabel: string;
  description: string;
  caution?: string;
  icon: LucideIcon;
  tone: "mint" | "amber" | "danger";
}

export const PERMISSION_MODES: PermissionMeta[] = [
  {
    value: "ask",
    label: "Ask approval",
    shortLabel: "Ask",
    description: "Review and approve file edits and commands in chat.",
    icon: ShieldCheck,
    tone: "mint",
  },
  {
    value: "auto_workspace",
    label: "Approve on my behalf",
    shortLabel: "Auto",
    description: "Auto-approve safe edits and allowlisted commands inside this folder.",
    icon: Sparkles,
    tone: "mint",
  },
  {
    value: "full_access",
    label: "Full access",
    shortLabel: "Full",
    description: "Direct file writes and broader command execution in this folder.",
    caution: "Use only in trusted repositories.",
    icon: Zap,
    tone: "amber",
  },
];

export const PERMISSION_META: Record<ProjectPermissionMode, PermissionMeta> = {
  ask: PERMISSION_MODES[0],
  auto_workspace: PERMISSION_MODES[1],
  full_access: PERMISSION_MODES[2],
};

export function permissionSelectOptions(): SelectOption[] {
  return PERMISSION_MODES.map((mode) => {
    const Icon = mode.icon;
    return {
      value: mode.value,
      label: mode.label,
      description: mode.caution ?? mode.description,
      badge: mode.shortLabel,
      icon: (
        <Icon
          aria-hidden="true"
          className={`h-3.5 w-3.5 ${mode.tone === "amber" ? "text-amber" : "text-mint"}`}
          strokeWidth={1.75}
        />
      ),
    };
  });
}

export function basenameFromPath(rawPath: string): string {
  const cleaned = rawPath.trim().replace(/[\\/]+$/, "");
  const parts = cleaned.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? "";
}
