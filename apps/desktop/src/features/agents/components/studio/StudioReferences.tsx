import { useEffect, useState } from "react";
import { Image as ImageIcon, Upload, X } from "lucide-react";
import { Button, StatusPill } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import type { ReferenceImageEntry, ReferencePrivacyTier, ToolPermission } from "../../../../types";
import { pickOpenFile, previewAgentReferenceImage, uploadAgentReferenceImage } from "../../api";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { SelectField } from "./StudioFields";

export function ReferenceThumbnail({ entry, detailed = false }: { entry: ReferenceImageEntry; detailed?: boolean }) {
  const [source, setSource] = useState("");
  useEffect(() => {
    let active = true;
    void previewAgentReferenceImage(entry.relative_path).then((url) => { if (active) setSource(url); }).catch(() => {});
    return () => { active = false; };
  }, [entry.relative_path]);

  return source ? <img src={source} alt={entry.filename} className={detailed
    ? "aspect-square w-full rounded-lg border border-border-subtle bg-surface-recessed object-contain"
    : "size-9 shrink-0 rounded-md border border-border-subtle object-cover"} />
    : <div className={`grid shrink-0 place-items-center rounded-md border border-border-subtle bg-surface-recessed text-muted ${detailed ? "aspect-square w-full" : "size-9"}`}>
      <ImageIcon className="size-4" strokeWidth={1.75} />
    </div>;
}

export function StudioReferences({ model }: { model: StudioModel }) {
  const entries = model.form.referenceImages ?? [];
  async function upload() {
    model.setBusy("reference");
    model.setError("");
    try {
      const picked = await pickOpenFile("image");
      if (!picked) return;
      const image = await uploadAgentReferenceImage({
        agentId: model.form.name,
        filename: picked.path.split(/[/\\]/).pop() ?? "reference",
        sourcePath: picked.path,
        privacyTier: "private",
      }, picked.token, true);
      if (!entries.some((entry) => entry.id === image.id)) model.patch({ referenceImages: [...entries, image] });
    } catch (reason) {
      model.setError(redactSecrets(String(reason)));
    } finally {
      model.setBusy(null);
    }
  }

  return <div className="space-y-2 border-t border-border-subtle pt-3">
    <div className="flex flex-wrap items-center justify-between gap-2">
      <div>
        <p className="text-xs font-medium text-primary">Style references</p>
        <p className="mt-0.5 text-[11px] text-muted">PNG, JPEG or WebP · EXIF removed locally</p>
      </div>
      <Button variant="compact" disabled={!model.valid || Boolean(model.busy) || !model.inTauri}
        title={model.valid ? undefined : "Choose a unique agent name and ID first"} onClick={() => void upload()}>
        <Upload className="size-3.5" strokeWidth={1.75} />{model.busy === "reference" ? "Uploading…" : "Upload image"}
      </Button>
    </div>
    {entries.map((entry) => <div key={entry.id} className="flex items-center gap-2 rounded-lg border border-border-subtle bg-surface-recessed p-2">
      <ReferenceThumbnail entry={entry} />
      <span className="min-w-0 flex-1 truncate text-xs text-secondary">{entry.filename}</span>
      <button type="button" className="rounded-md focus-visible:outline-mint" title="Toggle reference privacy"
        aria-label={`Reference privacy for ${entry.filename}: ${entry.privacy_tier}`}
        onClick={() => {
          const privacy_tier: ReferencePrivacyTier = entry.privacy_tier === "private" ? "public" : "private";
          model.patch({ referenceImages: entries.map((item) => item.id === entry.id ? { ...item, privacy_tier } : item) });
        }}>
        <StatusPill label={entry.privacy_tier === "private" ? "Private" : "Public"} tone={entry.privacy_tier === "private" ? "amber" : "neutral"} />
      </button>
      <button type="button" className="studio-icon-button size-7" aria-label={`Remove ${entry.filename}`}
        onClick={() => model.patch({ referenceImages: entries.filter((item) => item.id !== entry.id) })}>
        <X className="size-3.5" strokeWidth={1.75} />
      </button>
    </div>)}
    <SelectField label="Private reference cloud transfer" value={model.form.referenceTransferPolicy ?? "ask"}
      options={[{ value: "ask", label: "Ask for approval" }, { value: "deny", label: "Denied" }, { value: "allow", label: "Allowed" }]}
      onChange={(value) => model.patch({ referenceTransferPolicy: value as ToolPermission })} />
  </div>;
}
