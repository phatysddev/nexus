import { redactSecrets } from "../../../lib/redact";
import type { BrainCitation, SourceCitation, ToolCallTrace } from "../../../types";
import type { CitationDetailItem, SummaryMetric, UiMessage } from "../chat";
import { collapseHomePaths } from "./tableUtils";

export type CitationIconKind = "mail" | "book-open" | "table" | "folder" | "calendar" | "file-text";

export interface CitationRowItem {
  id: string;
  title: string;
  meta?: string;
  count: number;
  isFile: boolean;
  hoverTitle: string;
  path?: string;
  safeUrl?: string;
  copyText: string;
  isBrainFile: boolean;
}

export interface CitationGroup {
  id: string;
  label: string;
  icon: CitationIconKind;
  count: number;
  unitSingular: string;
  unitPlural: string;
  items: CitationRowItem[];
}

interface GroupDescriptor {
  id: string;
  label: string;
  icon: CitationIconKind;
  unitSingular: string;
  unitPlural: string;
}

interface MutableGroup extends GroupDescriptor {
  reportedCount: number;
  hasExplicitItems: boolean;
  itemMap: Map<string, CitationRowItem>;
}

const KNOWN_GROUPS: Array<[RegExp, GroupDescriptor]> = [
  [/gmail|mail/, { id: "gmail", label: "Gmail receipts", icon: "mail", unitSingular: "source", unitPlural: "sources" }],
  [/^brain$/, { id: "brain", label: "Personal Brain", icon: "book-open", unitSingular: "file", unitPlural: "files" }],
  [/sheets?/, { id: "sheets", label: "Google Sheets", icon: "table", unitSingular: "source", unitPlural: "sources" }],
  [/drive/, { id: "drive", label: "Google Drive", icon: "folder", unitSingular: "file", unitPlural: "files" }],
  [/calendar/, { id: "calendar", label: "Google Calendar", icon: "calendar", unitSingular: "source", unitPlural: "sources" }],
  [/^(?:filesystem|fs|workspace|files?)$/, { id: "workspace", label: "Workspace files", icon: "file-text", unitSingular: "file", unitPlural: "files" }],
  [/^(?:web|docs?|fetch|browser|search)$/, { id: "web", label: "Web / Docs", icon: "file-text", unitSingular: "source", unitPlural: "sources" }],
];

export function sanitizeDisplayText(raw: string): string {
  return collapseHomePaths(redactSecrets(raw.trim()));
}

export function isSafeExternalUrl(raw?: string): string | null {
  if (!raw) return null;
  try {
    const parsed = new URL(raw.trim());
    return parsed.protocol === "https:" || parsed.protocol === "http:" ? parsed.toString() : null;
  } catch {
    return null;
  }
}

export function extractSummaryMetrics(message?: UiMessage): SummaryMetric[] {
  const metrics: SummaryMetric[] = [];
  for (const item of message?.summaryMetrics ?? []) {
    const label = sanitizeDisplayText(item.label ?? "");
    const value = sanitizeDisplayText(item.value ?? "");
    if (!label || !value) continue;
    metrics.push({
      label,
      value,
      unit: item.unit ? sanitizeDisplayText(item.unit) || undefined : undefined,
      title: item.title ? redactSecrets(item.title.trim()) || undefined : undefined,
    });
  }
  return metrics;
}

export function extractUncertaintyNotes(message?: UiMessage): string[] {
  const seen = new Set<string>();
  const notes: string[] = [];
  const push = (raw?: string | null) => {
    const cleaned = raw ? sanitizeDisplayText(raw) : "";
    if (!cleaned || seen.has(cleaned)) return;
    seen.add(cleaned);
    notes.push(cleaned);
  };
  for (const note of message?.uncertaintyNotes ?? []) push(note);
  for (const run of message?.goalResult?.runs ?? []) push(run.parseWarning);
  return notes;
}

function classifyById(rawId: string, fallbackLabel?: string): GroupDescriptor {
  const id = rawId.trim().toLowerCase();
  const matched = KNOWN_GROUPS.find(([re]) => re.test(id));
  if (matched) return matched[1];
  const titled = rawId.split(/[-_\s]+/).filter(Boolean).map((p) => p[0].toUpperCase() + p.slice(1)).join(" ");
  const label = sanitizeDisplayText(fallbackLabel || titled || "Sources");
  const safeId = id || label.toLowerCase().replace(/[^a-z0-9]+/g, "-") || "mcp";
  return { id: `mcp:${safeId}`, label, icon: "file-text", unitSingular: "source", unitPlural: "sources" };
}

function ensureGroup(map: Map<string, MutableGroup>, desc: GroupDescriptor): MutableGroup {
  let group = map.get(desc.id);
  if (!group) {
    group = { ...desc, reportedCount: 0, hasExplicitItems: false, itemMap: new Map() };
    map.set(desc.id, group);
  }
  return group;
}

function upsertRow(group: MutableGroup, key: string, item: Omit<CitationRowItem, "id" | "count">) {
  const existing = group.itemMap.get(key);
  if (existing) {
    existing.count += 1;
    return;
  }
  group.itemMap.set(key, { ...item, id: `${group.id}:${group.itemMap.size}`, count: 1 });
}

function addDetailItem(group: MutableGroup, raw: CitationDetailItem) {
  const redactedFull = raw.path ? redactSecrets(raw.path.trim()) : undefined;
  const titleSource = raw.title.trim() || raw.path?.trim() || raw.url?.trim() || "";
  if (!titleSource) return;
  const title = sanitizeDisplayText(titleSource);
  const meta = raw.meta ? sanitizeDisplayText(raw.meta) || undefined : undefined;
  const safeUrl = isSafeExternalUrl(raw.url);
  const hoverTitle = redactedFull ?? (safeUrl ? redactSecrets(safeUrl) : title);
  const isFile = Boolean(raw.isFile ?? (raw.kind === "brain" || raw.kind === "workspace" || raw.kind === "drive" || raw.path));
  group.hasExplicitItems = true;
  upsertRow(group, `${redactedFull ?? safeUrl ?? title}::${meta ?? ""}`, {
    title,
    meta,
    isFile,
    hoverTitle,
    path: redactedFull,
    safeUrl: safeUrl ?? undefined,
    copyText: raw.copyText ? redactSecrets(raw.copyText) : hoverTitle,
    isBrainFile: raw.kind === "brain",
  });
}

function mergeBrainSources(map: Map<string, MutableGroup>, citations: BrainCitation[], sources: string[]) {
  const byFile = new Map<string, BrainCitation[]>();
  for (const hit of citations) {
    const file = hit.filePath?.trim();
    if (file) byFile.set(file, [...(byFile.get(file) ?? []), hit]);
  }
  for (const source of sources) {
    const file = source?.trim();
    if (file && !byFile.has(file)) byFile.set(file, []);
  }
  if (byFile.size === 0) return;

  const group = ensureGroup(map, classifyById("brain"));
  group.hasExplicitItems = true;
  for (const [filePath, hits] of byFile) {
    const full = redactSecrets(filePath);
    const collapsed = collapseHomePaths(full);
    const basename = collapsed.split(/[/\\]/).pop() || collapsed;
    const headings = [...new Set(hits.map((h) => sanitizeDisplayText(h.heading)).filter(Boolean))];
    const meta = headings.length > 0
      ? headings.length > 2 ? `${headings.slice(0, 2).join(" · ")} · +${headings.length - 2} more` : headings.join(" · ")
      : collapsed !== basename ? collapsed : undefined;
    group.itemMap.set(full, {
      id: `brain:${group.itemMap.size}`,
      title: basename,
      meta,
      count: Math.max(hits.length, 1),
      isFile: true,
      hoverTitle: full,
      path: full,
      copyText: full,
      isBrainFile: true,
    });
  }
  group.reportedCount = Math.max(group.reportedCount, group.itemMap.size);
}

function populateServerFallbackRows(group: MutableGroup, citation: SourceCitation, toolCalls: ToolCallTrace[]) {
  if (group.hasExplicitItems) return;
  const serverKey = citation.serverId.trim().toLowerCase();
  const matching = toolCalls.filter((t) => t.serverId.trim().toLowerCase() === serverKey);
  if (matching.length > 0) {
    for (const trace of matching) {
      const title = sanitizeDisplayText(trace.toolName || trace.serverId);
      const meta = trace.summary ? sanitizeDisplayText(trace.summary) : undefined;
      const copyText = redactSecrets(`${trace.serverId}:${trace.toolName}${meta ? ` — ${meta}` : ""}`);
      upsertRow(group, `${title}::${meta ?? ""}`, {
        title,
        meta,
        isFile: true,
        hoverTitle: copyText,
        copyText,
        isBrainFile: false,
      });
    }
    return;
  }
  const label = sanitizeDisplayText(citation.label || group.label);
  const unit = citation.count === 1 ? group.unitSingular : group.unitPlural;
  upsertRow(group, `summary:${label}`, {
    title: label,
    meta: `${citation.count} ${unit}`,
    isFile: false,
    hoverTitle: `${label} · ${citation.count} ${unit}`,
    copyText: `${label} (${citation.count} ${unit})`,
    isBrainFile: false,
  });
}

export function extractCitationGroups(message?: UiMessage): CitationGroup[] {
  if (!message) return [];
  const groups = new Map<string, MutableGroup>();

  for (const item of message.citationItems ?? []) {
    const key = item.kind === "mcp" ? item.groupLabel || "mcp" : item.kind;
    addDetailItem(ensureGroup(groups, classifyById(key, item.groupLabel)), item);
  }

  const toolCalls = message.toolCalls ?? [];
  for (const cit of message.citations ?? []) {
    if (!Number.isFinite(cit.count) || cit.count <= 0) continue;
    const group = ensureGroup(groups, classifyById(cit.serverId, cit.label));
    group.reportedCount += cit.count;
    populateServerFallbackRows(group, cit, toolCalls);
  }

  mergeBrainSources(groups, message.brainCitations ?? [], message.brainSources ?? []);

  return [...groups.values()].flatMap((group) => {
    const items = [...group.itemMap.values()];
    const count = group.id === "brain" ? items.length : Math.max(group.reportedCount, items.length);
    if (count <= 0 || items.length === 0) return [];
    return [{
      id: group.id,
      label: group.label,
      icon: group.icon,
      count,
      unitSingular: group.unitSingular,
      unitPlural: group.unitPlural,
      items,
    }];
  });
}
