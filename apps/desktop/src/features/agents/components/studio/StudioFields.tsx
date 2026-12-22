import { useId, useState, type ReactNode } from "react";
import { ChevronRight, Expand, X } from "lucide-react";
import { Keycap, Select } from "../../../../components/ui";
import type { SelectOption } from "../../../../components/ui/Select";
import { studioInput, studioLabel } from "../../studio";

export function Field({ label, children }: { label: string; children: ReactNode }) {
  return <label className={studioLabel}><span>{label}</span>{children}</label>;
}

export function SelectField({ label, value, options, onChange }: {
  label: string; value?: string | null; options: SelectOption[]; onChange: (value: string) => void;
}) {
  const id = useId();
  const selected = value ?? "";
  const all = selected && !options.some((option) => option.value === selected)
    ? [...options, { value: selected, label: selected }] : options;
  return <div className={studioLabel}>
    <label htmlFor={id}>{label}</label>
    <Select id={id} ariaLabel={label} options={all} value={selected} onChange={onChange} />
  </div>;
}

export function Disclosure({ title, summary, children, open }: {
  title: ReactNode; summary?: ReactNode; children: ReactNode; open?: boolean;
}) {
  return <details open={open} className="studio-disclosure group">
    <summary className="flex cursor-pointer list-none items-center gap-2 rounded-lg py-1.5 text-[13px] font-medium text-primary">
      <ChevronRight aria-hidden className="studio-chevron size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
      <span className="min-w-0 flex-1">{title}</span>
      {summary}
    </summary>
    <div className="studio-reveal mt-2 space-y-3">{children}</div>
  </details>;
}

export function Editor({ label, value, onChange }: { label: string; value?: string | null; onChange: (value: string) => void }) {
  const id = useId();
  const [expanded, setExpanded] = useState(false);
  return <div className={studioLabel}>
    <div className="flex items-center justify-between">
      <label htmlFor={id}>{label}</label>
      <button type="button" className="studio-icon-button size-6" aria-label={expanded ? "Shrink editor" : "Expand editor"}
        aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
        <Expand className="size-3.5" strokeWidth={1.75} />
      </button>
    </div>
    <textarea id={id} className={`${studioInput} min-h-[120px] resize-y font-mono leading-relaxed`} rows={expanded ? 12 : 4}
      value={value ?? ""} onChange={(e) => onChange(e.target.value)} />
  </div>;
}

export function ChipEditor({ label, values = [], onChange }: {
  label: string; values?: string[]; onChange: (value: string[]) => void;
}) {
  const id = useId();
  const [draft, setDraft] = useState("");
  function commit(value: string) {
    const parts = value.split(/[,，\n]/).map((part) => part.trim()).filter(Boolean);
    if (parts.length) onChange([...new Set([...values, ...parts])]);
    setDraft("");
  }

  return <div className={studioLabel}>
    <div className="flex items-center justify-between gap-3"><label htmlFor={id}>{label}</label><Keycap>Enter</Keycap></div>
    <div className="flex min-h-10 flex-wrap items-center gap-1.5 rounded-lg border border-border-subtle bg-surface-recessed p-1.5 focus-within:border-mint/60">
      {values.map((value, index) => <span key={`${value}-${index}`} className="flex max-w-full items-center gap-1 rounded-md bg-surface-elevated py-0.5 pr-1 pl-2 text-xs text-primary">
        <span className="wrap-anywhere">{value}</span>
        <button type="button" className="studio-icon-button size-5 shrink-0" aria-label={`Remove ${value}`}
          onClick={() => onChange(values.filter((_, current) => current !== index))}>
          <X className="size-3" strokeWidth={1.75} />
        </button>
      </span>)}
      <input id={id} className="min-w-20 flex-1 bg-transparent px-1.5 py-1 text-xs text-primary outline-none"
        placeholder={values.length ? "Add…" : "Type a tag…"} value={draft}
        onChange={(e) => setDraft(e.target.value)} onBlur={() => commit(draft)}
        onKeyDown={(e) => {
          if (!e.nativeEvent.isComposing && (e.key === "Enter" || e.key === ",")) {
            e.preventDefault();
            commit(draft);
          }
        }} />
    </div>
  </div>;
}
