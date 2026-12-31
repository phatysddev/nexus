import { collapseHomePath } from "../../lib/format";
import type { BrainIndexStatus, BrainScope, MemoryEntry } from "../../types";

export interface KnowledgeViewProps {
  memories: MemoryEntry[];
  configDir?: string | null;
  sidebarOpen: boolean;
  onToggleSidebar: () => void;
  onRefreshMemories: () => Promise<void>;
  onOpenSearchSettings?: () => void;
}

export type MemoryTab = "all" | BrainScope;

export const TABS: Array<{ id: MemoryTab; label: string }> = [
  { id: "all", label: "All" },
  { id: "personal", label: "Personal" },
  { id: "agents", label: "Agents" },
  { id: "projects", label: "Projects" },
];

export const SCOPE_LABEL: Record<BrainScope, string> = {
  personal: "Personal",
  agents: "Agents",
  projects: "Projects",
};

/** Displays the Brain directory beneath the configured runtime directory. */
export function collapseBrainPath(configDir?: string | null): string {
  if (!configDir?.trim()) return "~/.config/nexus/brain/";
  const collapsed = collapseHomePath(configDir.trim()).replace(/[\\/]+$/, "");
  return /[/\\]brain$/.test(collapsed) ? `${collapsed}/` : `${collapsed}/brain/`;
}

/** Consistent English short relative timestamp to avoid mixed-locale strings. */
export function formatShortRelativeTime(unixSeconds?: number | null): string {
  if (!unixSeconds || !Number.isFinite(unixSeconds)) return "Not synced";
  const diffSec = Math.max(0, Math.round(Date.now() / 1000 - unixSeconds));
  if (diffSec < 5) return "Just now";
  if (diffSec < 60) return `${diffSec}s ago`;
  const diffMin = Math.round(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHr = Math.round(diffMin / 60);
  if (diffHr < 24) return `${diffHr}h ago`;
  const diffDay = Math.round(diffHr / 24);
  if (diffDay < 30) return `${diffDay}d ago`;
  return new Intl.DateTimeFormat("en-US", { month: "short", day: "numeric" }).format(
    new Date(unixSeconds * 1000),
  );
}

/** Strips Markdown syntax and headings into a clean 1-line scannable excerpt. */
export function stripMarkdownExcerpt(content: string): string {
  const lines = content
    .replace(/```[\s\S]*?```/g, " ")
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#") && !/^[-*_]{3,}$/.test(line));
  const raw = lines.join(" ")
    .replace(/`([^`]+)`/g, "$1")
    .replace(/\*\*([^*]+)\*\*/g, "$1")
    .replace(/\*([^*]+)\*/g, "$1")
    .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
    .replace(/^[-*+]\s+/, "")
    .replace(/\s+/g, " ")
    .trim();
  return raw || "Empty document";
}

export function displayMemoryTitle(entry: Pick<MemoryEntry, "title" | "path">): string {
  const title = entry.title?.trim();
  if (title) return title;
  const base = entry.path.split("/").pop() ?? entry.path;
  return base.replace(/\.md$/i, "");
}

export function formatIndexMode(status: BrainIndexStatus | null): {
  label: string;
  shortLabel: string;
  tone: "mint" | "amber" | "neutral";
} {
  if (!status) return { label: "Indexing…", shortLabel: "Indexing…", tone: "neutral" };
  if (!status.semanticSearchEnabled || status.embeddingProvider === "disabled") {
    return { label: "Keyword (FTS)", shortLabel: "Keyword (FTS)", tone: "neutral" };
  }
  if (status.indexedChunks > 0 && status.vectorChunks >= status.indexedChunks) {
    return { label: "Hybrid (sqlite-vec + FTS5)", shortLabel: "Hybrid", tone: "mint" };
  }
  if (status.vectorChunks > 0 && status.vectorChunks < status.indexedChunks) {
    return {
      label: "Partial Hybrid (some chunks keyword-only)",
      shortLabel: "Partial Hybrid",
      tone: "amber",
    };
  }
  return { label: "Keyword (FTS)", shortLabel: "Keyword (FTS)", tone: "amber" };
}
