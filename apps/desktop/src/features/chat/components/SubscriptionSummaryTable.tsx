import { renderInlineMarkdown } from "./InlineMarkdown";

export function SubscriptionSummaryTable({ headers, alignments, rows }: {
  headers: string[];
  alignments: string[];
  rows: string[][];
}) {
  return (
    <div
      className="my-3 overflow-x-auto rounded-lg border border-border-subtle bg-canvas"
    >
      <table className="w-full border-collapse text-left text-[13px]">
        <thead>
          <tr className="border-b border-border-subtle bg-surface-elevated/60">
            {headers.map((h, colIdx) => (
              <th
                key={colIdx}
                className={`px-3.5 py-2 text-[11px] font-semibold uppercase tracking-wider text-muted ${
                  alignments[colIdx] === "right"
                    ? "text-right"
                    : alignments[colIdx] === "center"
                      ? "text-center"
                      : "text-left"
                }`}
              >
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="divide-y divide-border-subtle">
          {rows.map((row, rowIdx) => (
            <tr
              key={rowIdx}
              className="transition-colors hover:bg-surface-elevated/40"
            >
              {headers.map((_, colIdx) => {
                const cell = row[colIdx] ?? "";
                const isNumeric =
                  alignments[colIdx] === "right" ||
                  /\b(THB|USD|฿|\$)\b/.test(cell);
                return (
                  <td
                    key={colIdx}
                    className={`px-3.5 py-2 text-primary ${
                      alignments[colIdx] === "right"
                        ? "text-right"
                        : alignments[colIdx] === "center"
                          ? "text-center"
                          : "text-left"
                    } ${isNumeric ? "font-mono tabular-nums" : ""}`}
                  >
                    {renderInlineMarkdown(cell)}
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
