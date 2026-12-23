import { Select, SkeletonRows } from "../../components/ui";
import { collapseEmbeddedHomePaths } from "../../lib/format";
import { AuditLogPanel } from "./components/AuditLogPanel";
import { EmergencyStopCard } from "./components/EmergencyStopCard";
import { GovernanceLimitsCard } from "./components/GovernanceLimitsCard";
import { PrivacyRoutingCard } from "./components/PrivacyRoutingCard";
import { ScopedApprovalsPanel } from "./components/ScopedApprovalsPanel";
import {
  SettingsGroup,
  SettingsPageHeader,
  SettingsRow,
} from "./components/SettingsPrimitives";
import { usePrivacySettings } from "./hooks/usePrivacySettings";
import { type SettingsModel } from "./hooks/useSettings";

const ACTION_CATEGORIES: Array<{
  key: string;
  label: string;
  hint: string;
}> = [
  {
    key: "local_file_read",
    label: "Local file read",
    hint: "Read files inside registered project workspaces.",
  },
  {
    key: "local_file_write",
    label: "Local file write",
    hint: "Modify or create files in local directories.",
  },
  {
    key: "terminal_shell",
    label: "Terminal / shell",
    hint: "Execute local CLI commands, tests, or linters.",
  },
  {
    key: "git_operations",
    label: "Git operations",
    hint: "Create worktrees, commit, or interact with remotes.",
  },
  {
    key: "external_cloud_read",
    label: "External cloud read",
    hint: "Query Gmail receipts or read-only MCP resources.",
  },
  {
    key: "external_cloud_write",
    label: "External cloud write",
    hint: "Append Google Sheets rows or send outbound actions.",
  },
];

const AUTONOMY_MODES = [
  ["manual", "Manual", "Require approval for every tool & external write."],
  ["adaptive", "Adaptive", "Allowed reads run; writes pause for approval."],
  ["autonomous", "Autonomous", "Auto-run scoped policies up to run caps."],
] as const;

const POLICY_OPTIONS = [
  { value: "allow", label: "Allowed", dot: "mint" as const },
  { value: "ask", label: "Ask", dot: "amber" as const },
  { value: "deny", label: "Denied", dot: "danger" as const },
];

export function PrivacyPermissionsView({ model }: { model: SettingsModel }) {
  const {
    settings,
    loading,
    saving,
    confirmStop,
    setConfirmStop,
    stopping,
    stopReport,
    banner,
    error,
    setAutonomyLevel,
    setActionPolicy,
    updateLimits,
    saveCurrent,
    handleEmergencyStop,
  } = usePrivacySettings();

  return (
    <div className="pb-6">
      <SettingsPageHeader
        title="Privacy & Permissions"
        description="Autonomy policy, action permissions, and emergency controls."
      />

      {error && (
        <div
          role="alert"
          className="mb-5 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs text-danger"
        >
          {collapseEmbeddedHomePaths(error)}
        </div>
      )}
      {banner && (
        <div
          role="status"
          className="mb-5 rounded-lg border border-mint/30 bg-mint-bg px-3 py-2 text-xs text-mint"
        >
          {banner}
        </div>
      )}

      <PrivacyRoutingCard model={model} />

      {settings ? (
        <>
          <SettingsGroup
            title="Global autonomy level"
            description="Default governance mode applied across Native and External agents."
            divided={false}
            className="mt-8"
          >
            <div
              role="radiogroup"
              aria-label="Global autonomy level"
              className="grid grid-cols-1 gap-2.5 pt-3 sm:grid-cols-3"
            >
              {AUTONOMY_MODES.map(([id, label, hint]) => {
                const active = settings.governance.autonomyLevel === id;
                return (
                  <button
                    key={id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    disabled={saving}
                    onClick={() => setAutonomyLevel(id)}
                    className={`rounded-lg border px-3.5 py-3 text-left transition-colors disabled:opacity-50 ${
                      active
                        ? "border-mint/50 bg-mint-bg/60 text-primary"
                        : "border-border-subtle bg-transparent text-secondary hover:border-border-strong hover:text-primary"
                    }`}
                  >
                    <div
                      className={`text-[13px] font-medium ${
                        active ? "text-mint" : "text-primary"
                      }`}
                    >
                      {label}
                    </div>
                    <div className="mt-1 text-[11.5px] leading-snug text-muted">
                      {hint}
                    </div>
                  </button>
                );
              })}
            </div>
          </SettingsGroup>

          <SettingsGroup title="Action permissions matrix" className="mt-8">
            {ACTION_CATEGORIES.map((cat) => {
              const policy = settings.governance.actionMatrix[cat.key] ?? "ask";
              return (
                <SettingsRow
                  key={cat.key}
                  label={cat.label}
                  description={cat.hint}
                  control={
                    <Select
                      ariaLabel={`${cat.label} policy`}
                      size="sm"
                      align="right"
                      value={policy}
                      disabled={saving}
                      onChange={(val) =>
                        setActionPolicy(cat.key, val as "allow" | "ask" | "deny")
                      }
                      options={POLICY_OPTIONS}
                      className="w-[126px] border-transparent bg-transparent hover:border-border-subtle hover:bg-surface/60"
                    />
                  }
                />
              );
            })}
          </SettingsGroup>

          <GovernanceLimitsCard
            settings={settings}
            saving={saving}
            updateLimits={updateLimits}
            saveCurrent={saveCurrent}
          />
        </>
      ) : loading ? (
        <div className="mt-8">
          <SkeletonRows rows={3} />
        </div>
      ) : null}

      <ScopedApprovalsPanel />
      <AuditLogPanel />
      <EmergencyStopCard
        confirmStop={confirmStop}
        onConfirmChange={setConfirmStop}
        stopping={stopping}
        stopReport={stopReport}
        onTriggerStop={() => void handleEmergencyStop()}
      />
    </div>
  );
}
