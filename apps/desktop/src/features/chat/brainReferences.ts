import type { BrainCitation } from "../../types";

export function groupBrainReferences(citations: BrainCitation[], sources: string[]) {
  const byFile = new Map<string, Map<string, BrainCitation>>();
  const normalizePath = (path: string) =>
    path.trim().split(/[/\\]/).filter((part) => part && part !== ".").join("/");
  for (const hit of citations) {
    const file = normalizePath(hit.filePath ?? "");
    if (!file) continue;
    const heading = (hit.heading ?? "").trim().replace(/\s+/g, " ");
    const key = heading.toLowerCase();
    const sections = byFile.get(file) ?? new Map<string, BrainCitation>();
    const previous = sections.get(key);
    if (!previous || hit.score > previous.score) {
      sections.set(key, { ...hit, filePath: file, heading });
    }
    byFile.set(file, sections);
  }
  for (const source of sources) {
    const file = normalizePath(source ?? "");
    if (file && !byFile.has(file)) byFile.set(file, new Map());
  }
  return byFile;
}
