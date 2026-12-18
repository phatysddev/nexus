import { type ParsedPayload } from "../approvals";

export function DataPreviewTable({ parsedPayload }: { parsedPayload: ParsedPayload }) {
  return (
    <div>
      <div className="mb-2 text-[11px] font-semibold uppercase tracking-wider text-muted">
        DATA PREVIEW
      </div>
      {parsedPayload.rows.length === 0 ? (
        <div className="rounded-lg border border-border-subtle bg-canvas p-3 text-[11px] text-muted">
          No structured payload rows attached.
        </div>
      ) : (
        <div className="overflow-x-auto rounded-lg border border-border-subtle bg-canvas">
          <table className="w-full border-collapse text-left text-[11px]">
            <tbody className="divide-y divide-border-subtle">
              {parsedPayload.rows.map((row, rowIdx) => (
                <tr key={rowIdx}>
                  {row.map((cell, colIdx) => (
                    <td
                      key={colIdx}
                      className="px-2.5 py-1.5 font-mono text-primary"
                    >
                      {cell}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
