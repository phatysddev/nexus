import { useId, useState } from "react";
import { X } from "lucide-react";
import { Button } from "../../../components/ui";
import { inferCapability } from "../../../lib/modelCatalog";
import { redactSecrets } from "../../../lib/redact";
import type { CatalogModel, ModelCapability, ProviderStatus } from "../../../types/settings";
import { listProviderModels } from "../api";

const tags = [
  ["text", "Text"], ["image", "Image"], ["embedding", "Embed"],
] as const;

function CapabilityToggles({ label, selected, onChange, disabled }: {
  label: string;
  selected: ModelCapability[];
  onChange: (tags: ModelCapability[]) => void;
  disabled: boolean;
}) {
  return (
    <div role="group" aria-label={label} className="flex shrink-0 gap-1">
      {tags.map(([tag, name]) => (
        <button key={tag} type="button" disabled={disabled} aria-pressed={selected.includes(tag)}
          onClick={() => onChange(selected.includes(tag) ? selected.filter((item) => item !== tag) : [...selected, tag])}
          className="rounded border border-border-subtle px-1.5 py-0.5 text-[11px] text-secondary hover:text-primary aria-pressed:border-mint/30 aria-pressed:bg-mint-bg aria-pressed:text-mint">
          {name}
        </button>
      ))}
    </div>
  );
}

export function ModelCatalogEditor({ provider, models, onChange, dirty, disabled, cloudBlocked, syncing, setSyncing }: {
  provider: ProviderStatus;
  models: CatalogModel[];
  onChange: React.Dispatch<React.SetStateAction<CatalogModel[]>>;
  dirty: boolean;
  disabled: boolean;
  cloudBlocked: boolean;
  syncing: boolean;
  setSyncing: (value: boolean) => void;
}) {
  const inputId = useId();
  const [input, setInput] = useState("");
  const [capabilities, setCapabilities] = useState<ModelCapability[]>();
  const [hint, setHint] = useState("");
  const [syncMessage, setSyncMessage] = useState("");

  const prefix = `${provider.id}/`;
  function add(raw: string) {
    const seen = new Set(models.map(({ id }) => id));
    const additions: CatalogModel[] = [];
    const problems = new Set<string>();
    for (const part of raw.split(/[,\r\n]+/).filter((item) => item.trim())) {
      let id = part.trim();
      while (id.startsWith(prefix)) id = id.slice(prefix.length);
      if (!id || /[\s\p{Cc}]/u.test(id) || /\p{Cc}/u.test(part) || redactSecrets(id) !== id) {
        problems.add("Invalid model ID");
      } else if (seen.has(id)) {
        problems.add("Already in catalog");
      } else {
        seen.add(id);
        additions.push({ id, capabilities: capabilities ?? [inferCapability(id)] });
      }
    }
    if (additions.length) {
      onChange([...models, ...additions]);
      setCapabilities(undefined);
    }
    setHint([...problems].join(" · ") || (additions.length ? "" : "Enter a Model ID"));
    setInput("");
  }

  async function sync() {
    setSyncing(true);
    setSyncMessage("");
    try {
      const found = await listProviderModels(provider.id, true);
      const saved = new Set(provider.models.map(({ id }) => id));
      onChange((current) => {
        const keeping = new Set([...saved, ...current.map(({ id }) => id)]);
        return [...current, ...found.filter(({ id }) => !keeping.has(id))];
      });
      setSyncMessage("Catalog refreshed. Save changes to keep new models.");
    } catch (error) {
      setSyncMessage(redactSecrets(String(error)));
    } finally {
      setSyncing(false);
    }
  }

  return (
    <section className="space-y-2">
      <div className="flex items-center justify-between gap-2">
        <label htmlFor={inputId} className="text-xs font-medium text-primary">Model catalog</label>
        {dirty && <span className="text-[11px] text-muted">Unsaved changes</span>}
      </div>
      <div className="flex flex-wrap items-center gap-2">
        <input id={inputId} aria-label="Model ID" value={input} disabled={disabled}
          onChange={(event) => { setInput(event.target.value); setHint(""); }}
          onKeyDown={(event) => {
            if (event.key === "Enter" && !event.nativeEvent.isComposing) {
              event.preventDefault();
              add(input);
            }
          }}
          onPaste={(event) => {
            const value = event.clipboardData.getData("text");
            if (/[,\r\n]/.test(value)) {
              event.preventDefault();
              add(value);
            }
          }}
          placeholder="Model ID" className="min-w-32 flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary placeholder:text-muted" />
        <Button type="button" variant="secondary" disabled={disabled} onClick={() => add(input)}>Add model</Button>
        <CapabilityToggles label="New model capabilities" selected={capabilities ?? [inferCapability(input)]}
          onChange={setCapabilities} disabled={disabled} />
      </div>
      {hint && <p role="status" className="text-xs text-secondary">{hint}</p>}
      {models.length ? (
        <ul className="space-y-1">
          {models.map(({ id, capabilities: selected }) => (
            <li key={id} className="flex flex-wrap items-center gap-2 rounded-lg border border-border-subtle bg-surface-recessed px-2 py-1.5">
              <span title={id} className="min-w-24 flex-1 truncate font-mono text-xs text-primary">{id}</span>
              <CapabilityToggles label={`Capabilities for ${id}`} selected={selected} disabled={disabled}
                onChange={(next) => onChange(models.map((entry) => entry.id === id ? { ...entry, capabilities: next } : entry))} />
              <button type="button" aria-label={`Remove ${id}`} disabled={disabled}
                onClick={() => onChange(models.filter((entry) => entry.id !== id))}
                className="rounded p-1 text-muted hover:bg-surface-elevated hover:text-primary">
                <X className="h-3.5 w-3.5" strokeWidth={1.75} />
              </button>
            </li>
          ))}
        </ul>
      ) : <p className="text-xs text-muted">No models added yet. Enter a Model ID above or sync from provider.</p>}
      <Button type="button" variant="secondary" disabled={disabled || syncing || cloudBlocked || !provider.enabled}
        onClick={() => void sync()}>
        {syncing ? "Syncing…" : "Sync from provider"}
      </Button>
      {cloudBlocked && <p className="text-xs text-muted">Cloud sync and connection testing are blocked in Local-only mode.</p>}
      {syncMessage && <p role="status" className="text-xs text-secondary">{syncMessage}</p>}
    </section>
  );
}
