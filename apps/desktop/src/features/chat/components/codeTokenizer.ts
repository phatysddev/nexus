import {
  BUILTIN_TYPES,
  FAMILY_MAP,
  KEYWORDS,
  PUNCT,
  type CodeToken,
  type CodeTokenType,
} from "./codeGrammar";
import {
  DIGIT,
  nextNonSpace,
  pushToken,
  scanBlockComment,
  scanMarkdown,
  scanNumber,
  scanQuoted,
  scanRustChar,
  scanRustRawString,
} from "./codeScanners";

export type { CodeToken, CodeTokenType };

const ID_START = /[A-Za-z_]/;
const ID_CONT = /[A-Za-z0-9_]/;

export function normalizeLanguage(raw?: string): string | undefined {
  if (!raw) return undefined;
  const cleaned = raw.trim().toLowerCase().replace(/[^a-z0-9_+#-]/g, "");
  return cleaned || undefined;
}

export function isHighlightableLanguage(lang?: string): boolean {
  const norm = normalizeLanguage(lang);
  return norm !== undefined && norm in FAMILY_MAP;
}

export function tokenizeCode(code: string, rawLang?: string): CodeToken[] {
  const norm = normalizeLanguage(rawLang);
  const family = norm ? FAMILY_MAP[norm] : undefined;
  if (!family) return code ? [{ type: "plain", value: code }] : [];
  if (family === "md") return scanMarkdown(code);

  const out: CodeToken[] = [];
  const kws = KEYWORDS[family];
  const types = BUILTIN_TYPES[family];
  let i = 0;

  while (i < code.length) {
    const ch = code[i];
    const next = code[i + 1] ?? "";
    const atLineStart = i === 0 || code[i - 1] === "\n";

    // Comments
    if ((family === "rust" || family === "js" || family === "json") && ch === "/" && next === "/") {
      const end = code.indexOf("\n", i);
      const stop = end === -1 ? code.length : end;
      pushToken(out, "comment", code.slice(i, stop)); i = stop; continue;
    }
    if ((family === "rust" || family === "js" || family === "json" || family === "sql" || family === "css") && ch === "/" && next === "*") {
      const stop = scanBlockComment(code, i);
      pushToken(out, "comment", code.slice(i, stop)); i = stop; continue;
    }
    if (family === "sql" && ch === "-" && next === "-") {
      const end = code.indexOf("\n", i);
      const stop = end === -1 ? code.length : end;
      pushToken(out, "comment", code.slice(i, stop)); i = stop; continue;
    }
    if ((family === "py" || family === "kv") && ch === "#") {
      const end = code.indexOf("\n", i);
      const stop = end === -1 ? code.length : end;
      pushToken(out, "comment", code.slice(i, stop)); i = stop; continue;
    }
    if (family === "sh" && ch === "#" && (atLineStart || /\s/.test(code[i - 1]))) {
      const end = code.indexOf("\n", i);
      const stop = end === -1 ? code.length : end;
      pushToken(out, "comment", code.slice(i, stop)); i = stop; continue;
    }

    // Rust raw strings & char literals (avoid mis-parsing lifetimes like 'a or 'static)
    if (family === "rust") {
      const rawEnd = scanRustRawString(code, i);
      if (rawEnd !== null) { pushToken(out, "string", code.slice(i, rawEnd)); i = rawEnd; continue; }
      if (ch === "'") {
        const charEnd = scanRustChar(code, i);
        if (charEnd !== null) { pushToken(out, "string", code.slice(i, charEnd)); i = charEnd; continue; }
        pushToken(out, "type", ch); i += 1; continue;
      }
      if (ch === "b" && next === '"') {
        const stop = scanQuoted(code, i + 1, '"');
        pushToken(out, "string", code.slice(i, stop)); i = stop; continue;
      }
    }

    // Python triple quotes, prefixed strings & decorators
    if (family === "py") {
      const pref = /[frbuFRBU]/.test(ch) && (next === '"' || next === "'") ? 1 : 0;
      const q = code[i + pref];
      if (q === '"' || q === "'") {
        const triple = code.slice(i + pref, i + pref + 3) === q.repeat(3);
        const stop = triple
          ? (() => { const idx = code.indexOf(q.repeat(3), i + pref + 3); return idx === -1 ? code.length : idx + 3; })()
          : scanQuoted(code, i + pref, q);
        pushToken(out, "string", code.slice(i, stop)); i = stop; continue;
      }
      if (ch === "@" && ID_START.test(next)) {
        let j = i + 2; while (j < code.length && /[A-Za-z0-9_.]/.test(code[j])) j += 1;
        pushToken(out, "fn", code.slice(i, j)); i = j; continue;
      }
    }

    // TOML [section] headers
    if (family === "kv" && ch === "[" && atLineStart) {
      const close = code.indexOf("]", i + 1);
      const nl = code.indexOf("\n", i + 1);
      if (close !== -1 && (nl === -1 || close < nl)) {
        pushToken(out, "keyword", code.slice(i, close + 1)); i = close + 1; continue;
      }
    }

    // Shell variables
    if (family === "sh" && ch === "$") {
      if (next === "{") {
        const close = code.indexOf("}", i + 2);
        const stop = close === -1 ? code.length : close + 1;
        pushToken(out, "type", code.slice(i, stop)); i = stop; continue;
      }
      if (ID_START.test(next) || DIGIT.test(next)) {
        let j = i + 2; while (j < code.length && ID_CONT.test(code[j])) j += 1;
        pushToken(out, "type", code.slice(i, j)); i = j; continue;
      }
    }

    // CSS @rules, --custom-vars & hex colors
    if (family === "css") {
      if (ch === "@" && ID_START.test(next)) {
        let j = i + 2; while (j < code.length && /[A-Za-z0-9_-]/.test(code[j])) j += 1;
        pushToken(out, "keyword", code.slice(i, j)); i = j; continue;
      }
      if (ch === "-" && next === "-" && /[A-Za-z0-9_-]/.test(code[i + 2] ?? "")) {
        let j = i + 2; while (j < code.length && /[A-Za-z0-9_-]/.test(code[j])) j += 1;
        pushToken(out, "type", code.slice(i, j)); i = j; continue;
      }
      if (ch === "#" && /[0-9a-fA-F]/.test(next)) {
        let j = i + 1; while (j < code.length && /[0-9a-fA-F]/.test(code[j])) j += 1;
        pushToken(out, "number", code.slice(i, j)); i = j; continue;
      }
    }

    // Standard strings
    if (ch === '"' || (ch === "'" && family !== "rust") || (ch === "`" && family === "js")) {
      const stop = scanQuoted(code, i, ch, family === "sql" && ch === "'");
      const tokenType: CodeTokenType = family === "json" && ch === '"' && nextNonSpace(code, stop) === ":" ? "type" : "string";
      pushToken(out, tokenType, code.slice(i, stop)); i = stop; continue;
    }

    // Numbers
    if (DIGIT.test(ch) && (i === 0 || !ID_CONT.test(code[i - 1]))) {
      const stop = scanNumber(code, i);
      pushToken(out, "number", code.slice(i, stop)); i = stop; continue;
    }

    // Identifiers, keywords, types, functions & Rust macros
    if (ID_START.test(ch)) {
      let j = i + 1;
      const allowHyphen = family === "css" || family === "kv";
      while (j < code.length && (ID_CONT.test(code[j]) || (allowHyphen && code[j] === "-"))) j += 1;
      const word = code.slice(i, j);
      const cmp = family === "sql" ? word.toLowerCase() : word;
      const follow = nextNonSpace(code, j);
      let kind: CodeTokenType = "plain";
      if ((family === "css" && follow === ":") || kws?.has(cmp)) kind = "keyword";
      else if (family === "kv" && (follow === ":" || follow === "=")) kind = "type";
      else if (types?.has(cmp) || ((family === "rust" || family === "js" || family === "py") && /^[A-Z][A-Za-z0-9_]*$/.test(word) && follow !== "(")) kind = "type";
      else if (follow === "(" || (family === "rust" && code[j] === "!")) {
        kind = "fn";
        if (family === "rust" && code[j] === "!") j += 1;
      }
      pushToken(out, kind, code.slice(i, j)); i = j; continue;
    }

    if (PUNCT.has(ch)) { pushToken(out, "punctuation", ch); i += 1; continue; }
    pushToken(out, "plain", ch); i += 1;
  }

  return out;
}
