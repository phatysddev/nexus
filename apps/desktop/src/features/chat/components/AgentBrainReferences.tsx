import { useId, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { BrainCitation } from "../../../types";
import type { UiMessage } from "../chat";
import { TraceItems, TraceRow, traceLinkClass } from "./AgentTraceRow";

export function AgentBrainReferences({ msg }: { msg: UiMessage }) {
  const id = useId();
  const [file, setFile] = useState<string>();
  const [section, setSection] = useState<string>();
  const groups = new Map<string, BrainCitation[]>();
  for (const citation of msg.brainCitations ?? []) {
    const citations = groups.get(citation.filePath) ?? [];
    citations.push(citation);
    groups.set(citation.filePath, citations);
  }
  for (const source of msg.brainSources ?? []) {
    if (!groups.has(source)) groups.set(source, []);
  }
  if (!groups.size) return null;

  const sections = new Map<string, BrainCitation[]>();
  for (const citation of (file && groups.get(file)) || []) {
    const matches = sections.get(citation.heading) ?? [];
    matches.push(citation);
    sections.set(citation.heading, matches);
  }

  return (
    <TraceRow label="Brain">
      <TraceItems>
        {[...groups].map(([path, citations]) => {
          const label = redactSecrets(path.split(/[/\\]/).pop() || path);
          return citations.length ? (
            <button
              key={path}
              type="button"
              title={redactSecrets(path)}
              aria-expanded={file === path}
              aria-controls={id}
              className={`font-mono text-left wrap-anywhere tabular-nums ${traceLinkClass}`}
              onClick={() => { setFile(file === path ? undefined : path); setSection(undefined); }}
            >
              {label}{citations.length > 1 && ` ×${citations.length}`}
            </button>
          ) : <span key={path} title={redactSecrets(path)} className="font-mono tabular-nums">{label}</span>;
        })}
      </TraceItems>
      <div id={id} hidden={!file} className="mt-0.5">
        <TraceItems>
          {[...sections.keys()].map((heading) => (
            <button
              key={heading}
              type="button"
              aria-expanded={heading === section}
              aria-controls={`${id}-matches`}
              className={`text-left wrap-anywhere ${traceLinkClass}`}
              onClick={() => setSection(heading === section ? undefined : heading)}
            >
              {redactSecrets(heading) || "Matched text"}
            </button>
          ))}
        </TraceItems>
        <ul id={`${id}-matches`} hidden={section === undefined} className="mt-0.5 space-y-1">
          {section !== undefined && sections.get(section)?.map((citation, index) => (
            <li key={index} className="wrap-anywhere">
              <span className="text-muted">
                {citation.matchMode}{Number.isFinite(citation.score) && <> · <span className="font-mono tabular-nums" title={String(citation.score)}>{citation.score.toFixed(2)}</span></>}
              </span>
              {citation.snippet && <p className="text-secondary">{redactSecrets(citation.snippet)}</p>}
            </li>
          ))}
        </ul>
      </div>
    </TraceRow>
  );
}
