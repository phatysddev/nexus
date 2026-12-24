import { useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import { Button } from "../../../components/ui";
import { redactSecrets } from "../../../lib/redact";
import type { ProfileConfig } from "../../../types";
import { isTauriRuntime, updateProfile } from "../api";

const fields = [
  { key: "displayName", label: "Display name", maxLength: 80, required: true },
  { key: "workspaceSubtitle", label: "Workspace subtitle", maxLength: 120 },
  { key: "timezone", label: "Timezone", maxLength: 80, required: true, placeholder: "system or Asia/Bangkok" },
  { key: "displayCurrency", label: "Display currency", maxLength: 3, required: true, placeholder: "USD" },
] as const;

export function ProfileView({ profile, onProfileUpdated }: {
  profile: ProfileConfig;
  onProfileUpdated: (profile: ProfileConfig) => void;
}) {
  const [draft, setDraft] = useState(profile);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const toast = useToast();
  const dirty = fields.some(({ key }) => draft[key] !== profile[key]);

  async function save() {
    if (saving || !dirty || !isTauriRuntime()) return;
    setError(null);
    const timezone = draft.timezone.trim();
    try {
      if (timezone !== "system") new Intl.DateTimeFormat(undefined, { timeZone: timezone });
    } catch {
      setError("Enter a supported timezone such as system, UTC, or Asia/Bangkok.");
      return;
    }
    setSaving(true);
    try {
      const saved = await updateProfile({ ...draft, timezone });
      setDraft(saved);
      onProfileUpdated(saved);
      toast.success("Profile saved");
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setSaving(false);
    }
  }

  return (
    <form onSubmit={(event) => { event.preventDefault(); void save(); }}>
      <div className="divide-y divide-border-subtle border-y border-border-subtle">
        {fields.map((field) => (
          <div key={field.key} className="flex flex-wrap items-center justify-between gap-2 py-3">
            <label htmlFor={`profile-${field.key}`} className="text-[13px] font-medium text-primary">
              {field.label}
            </label>
            <input
              id={`profile-${field.key}`}
              value={draft[field.key]}
              onChange={(event) => setDraft({ ...draft, [field.key]: event.target.value })}
              placeholder={"placeholder" in field ? field.placeholder : undefined}
              maxLength={field.maxLength}
              required={"required" in field && field.required}
              disabled={saving}
              className="h-9 w-full rounded-lg border border-border-subtle bg-surface-recessed px-3 text-[13px] text-primary outline-none focus:border-mint sm:w-[248px]"
            />
          </div>
        ))}
      </div>
      {error && <p role="alert" className="mt-3 text-xs text-danger">{error}</p>}
      <div className="mt-4 flex justify-end gap-2">
        <Button variant="secondary" disabled={!dirty || saving} onClick={() => {
          setDraft(profile);
          setError(null);
        }}>Reset edits</Button>
        <Button type="submit" variant="primary" disabled={!dirty || saving || !isTauriRuntime()}>
          {saving ? "Saving…" : "Save profile"}
        </Button>
      </div>
    </form>
  );
}
