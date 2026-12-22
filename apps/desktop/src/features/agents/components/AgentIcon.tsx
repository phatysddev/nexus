/// <reference lib="es2022.intl" />

import {
  BookOpen, Bot, Calendar, Code, Cpu, GitBranch, Image, Layers, Mail, Palette,
  Receipt, Search, Shield, Sparkles, SquareCheck, Table, Terminal, Wand,
  type LucideIcon,
} from "lucide-react";
import { useState } from "react";
import type { AgentArchetype } from "../../../types";

const presets = new Map<string, LucideIcon>([
  ["bot", Bot], ["sparkles", Sparkles], ["image", Image], ["palette", Palette],
  ["mail", Mail], ["receipt", Receipt], ["shield", Shield], ["terminal", Terminal],
  ["code", Code], ["git-branch", GitBranch], ["book-open", BookOpen],
  ["calendar", Calendar], ["search", Search], ["wand", Wand], ["cpu", Cpu],
  ["layers", Layers],
]);

export const agentIconPresets = [...presets.keys()];

const fallbacks: Record<AgentArchetype, LucideIcon> = {
  native: Bot,
  external: Terminal,
  generative: Image,
};

const capabilityGlyphs = new Map([...presets, ["table", Table], ["check-square", SquareCheck]]);
const graphemes = typeof Intl.Segmenter === "function"
  ? new Intl.Segmenter(undefined, { granularity: "grapheme" })
  : null;

function localSource(value: string): string | null {
  // Keep bundled icons in their own path and let Tauri enforce its asset scope.
  const match = /^(\/|asset:\/\/localhost\/)([\w./-]+\.(?:png|jpg|jpeg|webp|gif|svg))$/i.exec(value);
  if (!match || match[0] !== value) return null;
  return match[2].split("/").every((part) => part && part !== "." && part !== "..") ? value : null;
}

export function customGlyph(value: string): string | null {
  const glyph = value.replace(/^custom:/, "");
  if (glyph.length > 64 || !/[\p{S}\p{Regional_Indicator}\u20E3]/u.test(glyph)) return null;
  if (!/^[\p{S}\p{M}\p{Regional_Indicator}\u{E0020}-\u{E007F}\d#*\u200D]+$/u.test(glyph)) return null;
  const segments = graphemes?.segment(glyph) ?? glyph;
  return [...segments].length <= 2 ? glyph : null;
}

export function AgentIcon({ archetype, icon, compact = false }: {
  archetype: AgentArchetype;
  icon?: string | null;
  compact?: boolean;
}) {
  const value = icon?.trim() ?? "";
  const source = localSource(value);
  const [failedSource, setFailedSource] = useState<string | null>(null);
  const glyph = customGlyph(value);
  const Icon = presets.get(value) ?? fallbacks[archetype];

  return (
    <span aria-hidden="true" className={`grid shrink-0 place-items-center overflow-hidden rounded-lg border border-border-subtle bg-surface-recessed text-secondary ${compact ? "size-8" : "size-9"}`}>
      {source && failedSource !== source ? (
        <img src={source} alt="" className="size-5 object-contain" onError={() => setFailedSource(source)} />
      ) : glyph ? (
        <span className="text-sm leading-none">{glyph}</span>
      ) : (
        <Icon className="size-[17px]" strokeWidth={1.75} />
      )}
    </span>
  );
}

export function TemplateCapabilityIcon({ name }: { name: string }) {
  const Icon = capabilityGlyphs.get(name);
  const label = name.replace(/-/g, " ");
  return Icon ? <span title={label} aria-label={label} role="img"><Icon className="size-3.5" strokeWidth={1.75} /></span> : null;
}
