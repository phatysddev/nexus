import { Children, cloneElement, isValidElement, type ReactNode } from "react";

export type ColumnAlign = "left" | "center" | "right";

export interface ColumnMeta {
  align: ColumnAlign;
  numeric: boolean;
  wide: boolean;
}

export interface TableMeta {
  headers: string[];
  rows: string[][];
  columns: ColumnMeta[];
  hasSummaryRow: boolean;
}

export interface HastNode {
  type?: string;
  tagName?: string;
  value?: string;
  properties?: Record<string, unknown>;
  children?: HastNode[];
}

const HOME_PATH_RE =
  /(?:\/(?:Users|home)\/[^/\s"'`<>()]+(?=\/|$|\s|["'`<>().,;:])|[A-Za-z]:[\\/]Users[\\/][^\\/\s"'`<>()]+(?=[\\/]|$|\s|["'`<>().,;:]))/g;

const PLACEHOLDER_RE = /^(?:|[-–—]+|n\/a|none)$/i;

const NUMERIC_CELL_RE =
  /^[+-]?(?:(?:[฿$€¥£]|THB|USD|EUR|JPY|GBP)\s*)?(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?(?:\s*(?:%|THB|USD|EUR|JPY|GBP|ms|s|m|h|sec|min|hr|KB|MB|GB|TB|B|px|rem|tok|tokens|x))?(?:\s*\/\s*(?:mo|month|yr|year|day|hr|wk))?$/i;

const SUMMARY_LABEL_RE =
  /^(?:(?:estimated\s+total|grand\s+total|subtotal|total)(?=$|[\s:(-])|ยอดรวม|รวม)/i;

const PLAIN_SIGNED_NUMBER_RE = /^-(?:\d{1,3}(?:,\d{3})+|\d+)(?:\.\d+)?$/;

function stripEmphasis(raw: string): string {
  return raw.trim().replace(/^(\*\*|__|\*|_)+/, "").replace(/(\*\*|__|\*|_)+$/, "").trim();
}

export function collapseHomePaths(text: string): string {
  return text.replace(HOME_PATH_RE, "~");
}

export function collapseHomePathsInNode(node: ReactNode): ReactNode {
  if (typeof node === "string") return collapseHomePaths(node);
  if (node == null || typeof node === "number" || typeof node === "boolean") return node;
  if (Array.isArray(node)) {
    return node.map((child, idx) => {
      const next = collapseHomePathsInNode(child);
      if (isValidElement(next) && next.key == null) {
        return cloneElement(next, { key: idx });
      }
      return next;
    });
  }
  if (isValidElement<{ children?: ReactNode }>(node) && node.props.children !== undefined) {
    const nextChildren = collapseHomePathsInNode(node.props.children);
    if (nextChildren === node.props.children) return node;
    return cloneElement(node, undefined, nextChildren);
  }
  return node;
}

export function extractNodeText(node: ReactNode): string {
  if (node == null || typeof node === "boolean") return "";
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(extractNodeText).join("");
  if (isValidElement<{ children?: ReactNode }>(node)) {
    return extractNodeText(node.props.children);
  }
  return Children.toArray(node).map(extractNodeText).join("");
}

export function isPlaceholderCell(raw: string): boolean {
  return PLACEHOLDER_RE.test(stripEmphasis(raw));
}

export function isNumericCell(raw: string): boolean {
  const cleaned = stripEmphasis(raw);
  if (!cleaned) return false;
  return NUMERIC_CELL_RE.test(cleaned);
}

export function isSummaryLabel(raw: string): boolean {
  const cleaned = stripEmphasis(raw);
  if (!cleaned) return false;
  return SUMMARY_LABEL_RE.test(cleaned);
}

export function computeTableMeta(
  rawHeaders: string[],
  rawRows: string[][],
  explicitAlignments?: Array<ColumnAlign | undefined>,
): TableMeta {
  const headers = rawHeaders.map((h) => collapseHomePaths(h.trim()));
  const rows = rawRows.map((row) => row.map((cell) => collapseHomePaths(cell.trim())));
  const colCount = Math.max(headers.length, ...rows.map((r) => r.length), 0);

  const columns: ColumnMeta[] = Array.from({ length: colCount }, (_, colIdx) => {
    const nonPlaceholder = rows
      .map((row) => row[colIdx] ?? "")
      .filter((cell) => !isPlaceholderCell(cell));
    const numericCount = nonPlaceholder.filter(isNumericCell).length;
    const isNumericCol =
      nonPlaceholder.length > 0 && numericCount > nonPlaceholder.length / 2;
    const explicit = explicitAlignments?.[colIdx];
    const align: ColumnAlign = explicit ?? (isNumericCol ? "right" : "left");
    const maxLen = Math.max(
      headers[colIdx]?.length ?? 0,
      ...rows.map((r) => (r[colIdx] ?? "").length),
      0,
    );
    return {
      align,
      numeric: isNumericCol,
      wide: !isNumericCol && maxLen >= 28,
    };
  });

  const lastRow = rows[rows.length - 1];
  const hasSummaryRow = Boolean(lastRow && isSummaryLabel(lastRow[0] ?? ""));

  return { headers, rows, columns, hasSummaryRow };
}

function readHastText(node: HastNode): string {
  if (node.type === "text" && typeof node.value === "string") return node.value;
  if (!Array.isArray(node.children)) return "";
  return node.children.map(readHastText).join("");
}

function readHastAlign(node: HastNode): ColumnAlign | undefined {
  const align = node.properties?.align;
  if (align === "left" || align === "center" || align === "right") return align;
  const style = node.properties?.style;
  if (typeof style === "string") {
    if (/text-align\s*:\s*right/i.test(style)) return "right";
    if (/text-align\s*:\s*center/i.test(style)) return "center";
    if (/text-align\s*:\s*left/i.test(style)) return "left";
  }
  return undefined;
}

function elementChildren(node: HastNode | undefined, tag?: string): HastNode[] {
  if (!node?.children) return [];
  return node.children.filter(
    (child) => child.type === "element" && (!tag || child.tagName === tag),
  );
}

export function extractTableFromHast(tableNode?: HastNode): TableMeta {
  const thead = elementChildren(tableNode, "thead")[0];
  const tbody = elementChildren(tableNode, "tbody")[0];

  const headerRow = elementChildren(thead, "tr")[0];
  const headerCells = elementChildren(headerRow, "th");
  const headers = headerCells.map(readHastText);
  const explicitAlignments: Array<ColumnAlign | undefined> = headerCells.map(readHastAlign);

  const bodyRows = elementChildren(tbody, "tr");
  const rows = bodyRows.map((tr) => {
    const cells = elementChildren(tr, "td");
    cells.forEach((td, idx) => {
      if (!explicitAlignments[idx]) {
        const tdAlign = readHastAlign(td);
        if (tdAlign) explicitAlignments[idx] = tdAlign;
      }
    });
    return cells.map(readHastText);
  });

  return computeTableMeta(headers, rows, explicitAlignments);
}

export function neutralizeCsvCell(value: string): string {
  let safe = value;
  const first = safe[0];
  if (
    first === "=" ||
    first === "+" ||
    first === "@" ||
    first === "\t" ||
    first === "\r" ||
    (first === "-" && !PLAIN_SIGNED_NUMBER_RE.test(safe))
  ) {
    safe = `'${safe}`;
  }
  if (/[",\n\r]/.test(safe)) {
    return `"${safe.replace(/"/g, '""')}"`;
  }
  return safe;
}

export function serializeTableCsv(headers: string[], rows: string[][]): string {
  const lines: string[] = [];
  if (headers.length > 0) {
    lines.push(headers.map(neutralizeCsvCell).join(","));
  }
  for (const row of rows) {
    lines.push(row.map(neutralizeCsvCell).join(","));
  }
  return lines.join("\n");
}

function escapeMdCell(value: string): string {
  return value.replace(/\r?\n/g, " ").replace(/\|/g, "\\|").trim();
}

export function serializeTableMarkdown(
  headers: string[],
  rows: string[][],
  alignments: ColumnAlign[],
): string {
  const colCount = Math.max(headers.length, ...rows.map((r) => r.length), 0);
  if (colCount === 0) return "";
  const padRow = (cells: string[]) =>
    Array.from({ length: colCount }, (_, i) => escapeMdCell(cells[i] ?? ""));
  const sep = Array.from({ length: colCount }, (_, i) => {
    const a = alignments[i] ?? "left";
    if (a === "right") return "---:";
    if (a === "center") return ":---:";
    return "---";
  });
  const lines = [
    `| ${padRow(headers).join(" | ")} |`,
    `| ${sep.join(" | ")} |`,
    ...rows.map((row) => `| ${padRow(row).join(" | ")} |`),
  ];
  return lines.join("\n");
}
