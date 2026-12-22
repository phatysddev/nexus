import type { CodeToken, CodeTokenType } from "./codeGrammar";

export const DIGIT = /[0-9]/;

export function pushToken(out: CodeToken[], type: CodeTokenType, value: string) {
  if (!value) return;
  const last = out[out.length - 1];
  if (last && last.type === type && type === "plain") {
    last.value += value;
  } else {
    out.push({ type, value });
  }
}

export function scanQuoted(src: string, start: number, quote: string, doubleEscape = false): number {
  let i = start + 1;
  while (i < src.length) {
    const ch = src[i];
    if (doubleEscape && ch === quote) {
      if (src[i + 1] === quote) { i += 2; continue; }
      return i + 1;
    }
    if (!doubleEscape && ch === "\\") { i += Math.min(2, src.length - i); continue; }
    if (ch === quote) return i + 1;
    if (quote !== "`" && ch === "\n") return i;
    i += 1;
  }
  return src.length;
}

export function scanNumber(src: string, start: number): number {
  let i = start;
  if (src[i] === "0" && /[xXbBoO]/.test(src[i + 1] ?? "")) {
    i += 2;
    while (i < src.length && /[0-9a-fA-F_]/.test(src[i])) i += 1;
  } else {
    while (i < src.length && /[0-9_]/.test(src[i])) i += 1;
    if (src[i] === "." && DIGIT.test(src[i + 1] ?? "")) {
      i += 1;
      while (i < src.length && /[0-9_]/.test(src[i])) i += 1;
    }
    if (/[eE]/.test(src[i] ?? "")) {
      const next = src[i + 1];
      if (DIGIT.test(next ?? "") || ((next === "+" || next === "-") && DIGIT.test(src[i + 2] ?? ""))) {
        i += next === "+" || next === "-" ? 2 : 1;
        while (i < src.length && /[0-9_]/.test(src[i])) i += 1;
      }
    }
  }
  while (i < src.length && /[A-Za-z0-9_%]/.test(src[i])) i += 1;
  return i;
}

export function scanBlockComment(src: string, start: number): number {
  const end = src.indexOf("*/", start + 2);
  return end === -1 ? src.length : end + 2;
}

export function scanRustRawString(src: string, start: number): number | null {
  let i = start;
  if (src[i] === "b") i += 1;
  if (src[i] !== "r") return null;
  i += 1;
  let hashes = 0;
  while (src[i] === "#") { hashes += 1; i += 1; }
  if (src[i] !== '"') return null;
  const close = '"' + "#".repeat(hashes);
  const end = src.indexOf(close, i + 1);
  return end === -1 ? src.length : end + close.length;
}

export function scanRustChar(src: string, start: number): number | null {
  if (src[start] !== "'") return null;
  const next = src[start + 1];
  if (!next) return null;
  if (next === "\\") {
    const end = src.indexOf("'", start + 2);
    if (end !== -1 && end - start <= 12 && !src.slice(start, end).includes("\n")) return end + 1;
    return null;
  }
  if (src[start + 2] === "'" && next !== "\n") return start + 3;
  return null;
}

export function scanMarkdown(src: string): CodeToken[] {
  const out: CodeToken[] = [];
  const lines = src.split(/(\n)/);
  for (const part of lines) {
    if (part === "\n") { pushToken(out, "plain", part); continue; }
    if (/^\s{0,3}#{1,6}\s/.test(part)) { pushToken(out, "keyword", part); continue; }
    if (/^\s*>\s?/.test(part)) { pushToken(out, "comment", part); continue; }
    const listMatch = part.match(/^(\s*(?:[-*+]|\d+\.)\s+)(.*)$/);
    let rest = part;
    if (listMatch) { pushToken(out, "punctuation", listMatch[1]); rest = listMatch[2]; }
    const inline = rest.split(/(`[^`\n]*`)/g);
    for (const seg of inline) {
      if (seg.startsWith("`") && seg.endsWith("`") && seg.length >= 2) pushToken(out, "string", seg);
      else pushToken(out, "plain", seg);
    }
  }
  return out;
}

export function nextNonSpace(src: string, from: number): string {
  let i = from;
  while (i < src.length && (src[i] === " " || src[i] === "\t")) i += 1;
  return src[i] ?? "";
}
