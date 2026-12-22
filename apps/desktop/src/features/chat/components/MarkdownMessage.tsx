import { redactSecrets } from "../../../lib/redact";
import { renderInlineMarkdown } from "./InlineMarkdown";
import { SubscriptionSummaryTable } from "./SubscriptionSummaryTable";

export function parseTableRow(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((c) => c.trim());
}

export function isSeparatorRow(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes("|") || !trimmed.includes("-")) return false;
  return /^\|?[\s:|-]+\|?$/.test(trimmed);
}

const codeFence = /^\s*(`{3,}|~{3,})\s*(\S*)\s*$/;

export function MarkdownMessage({ content }: { content: string }) {
  const lines = content.split("\n");
  const blocks: React.ReactNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];

    const fence = line.match(codeFence);
    if (fence) {
      const marker = fence[1];
      const isDiff = fence[2].toLowerCase() === "diff";
      const code: string[] = [];
      i++;
      while (i < lines.length) {
        const closing = lines[i].trim();
        if (closing.length >= marker.length && [...closing].every((char) => char === marker[0])) {
          i++;
          break;
        }
        code.push(lines[i++]);
      }
      blocks.push(
        <pre
          key={`code-${i}`}
          tabIndex={0}
          aria-label={isDiff ? "Unified diff" : "Code block"}
          className="max-h-96 overflow-auto rounded-lg border border-border-subtle bg-surface-recessed py-2 font-mono text-[11px] leading-5 text-secondary"
        >
          {isDiff ? code.map((diffLine, index) => (
            <span
              key={index}
              className={`block w-max min-w-full px-3 ${diffLine.startsWith("+") ? "bg-mint-bg text-mint" :
                diffLine.startsWith("-") ? "bg-danger-bg text-danger" : ""}`}
            >
              {redactSecrets(diffLine) || " "}
            </span>
          )) : <code className="block w-max px-3">{code.join("\n")}</code>}
        </pre>,
      );
      continue;
    }

    // Markdown pipe table
    if (
      line.trim().startsWith("|") &&
      i + 1 < lines.length &&
      isSeparatorRow(lines[i + 1])
    ) {
      const headers = parseTableRow(line);
      const alignments = parseTableRow(lines[i + 1]).map((cell) => {
        if (cell.endsWith(":") && !cell.startsWith(":")) return "right";
        if (cell.startsWith(":") && cell.endsWith(":")) return "center";
        return "left";
      });
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().startsWith("|")) {
        rows.push(parseTableRow(lines[i]));
        i += 1;
      }

      blocks.push(

        <SubscriptionSummaryTable key={`tbl-${i}`} headers={headers} alignments={alignments} rows={rows} />,
      );
      continue;
    }

    // Headings
    const headingMatch = line.match(/^(#{1,3})\s+(.+)$/);
    if (headingMatch) {
      blocks.push(
        <h3
          key={`h-${i}`}
          className="mt-2 mb-1 text-sm font-semibold text-primary"
        >
          {renderInlineMarkdown(headingMatch[2])}
        </h3>,
      );
      i += 1;
      continue;
    }

    // Bullet list items
    if (/^\s*[-*]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*]\s+/, ""));
        i += 1;
      }
      blocks.push(
        <ul key={`ul-${i}`} className="my-1.5 list-disc space-y-1 pl-5">
          {items.map((item, idx) => (
            <li key={idx}>{renderInlineMarkdown(item)}</li>
          ))}
        </ul>,
      );
      continue;
    }

    if (line.trim() === "") {
      i += 1;
      continue;
    }

    // Paragraph lines
    const paraLines = [lines[i++]];
    while (
      i < lines.length &&
      lines[i].trim() !== "" &&
      !codeFence.test(lines[i]) &&
      !lines[i].trim().startsWith("|") &&
      !/^#{1,3}\s+/.test(lines[i]) &&
      !/^\s*[-*]\s+/.test(lines[i])
    ) {
      paraLines.push(lines[i]);
      i += 1;
    }
    blocks.push(
      <p key={`p-${i}`} className="whitespace-pre-wrap">
        {renderInlineMarkdown(paraLines.join("\n"))}
      </p>,
    );
  }

  return <div className="space-y-2">{blocks}</div>;
}
