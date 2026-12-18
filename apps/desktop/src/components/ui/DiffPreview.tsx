import type { WorktreeDiff } from "../../types";

export function DiffPreview({ diff }: { diff: WorktreeDiff }) {
  return (
    <div className="min-w-0 space-y-3 text-xs">
      <details open className="rounded-lg border border-border-subtle bg-canvas p-3">
        <summary className="cursor-pointer font-medium text-primary">
          Files changed · {diff.files.length} <span className="text-mint">+{diff.insertions}</span> / <span className="text-danger">-{diff.deletions}</span>
        </summary>
        <ul className="mt-2 max-h-44 space-y-2 overflow-y-auto">
          {diff.files.map((file, index) => (
            <li key={index} className="break-all font-mono text-[11px] text-secondary">
              <span className="text-primary">{file.path}</span> · {file.status} +{file.insertions} / -{file.deletions}
            </li>
          ))}
        </ul>
      </details>
      <pre tabIndex={0} aria-label="Unified diff" className="max-h-96 overflow-auto rounded-lg border border-border-subtle bg-canvas py-2 font-mono text-[11px] leading-5 text-secondary">
        {diff.preview.split("\n").map((line, i) => (
          <span key={i} className={`block w-max min-w-full px-2 ${line.startsWith("+") ? "bg-mint-bg text-mint" : line.startsWith("-") ? "bg-danger-bg text-danger" : ""}`}>{line || " "}</span>
        ))}
      </pre>
      {diff.truncated && <p className="text-amber">Preview truncated. Approval includes all listed changes.</p>}
    </div>
  );
}
