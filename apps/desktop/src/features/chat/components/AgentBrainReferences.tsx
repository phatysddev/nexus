import { useId, useState } from "react";
import { redactSecrets } from "../../../lib/redact";
import { groupBrainReferences } from "../brainReferences";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import type { UiMessage } from "../chat";
import { TraceItems, TraceRow, traceLinkClass } from "./AgentTraceRow";

export function AgentBrainReferences({ msg }: { msg: UiMessage }) {
  const id = useId();
  const [file, setFile] = useState<string>();
  const [section, setSection] = useState<string>();
  const groups = groupBrainReferences(msg.brainCitations ?? [], msg.brainSources ?? []);
  if (!groups.size) return null;

  const hits = file ? groups.get(file) : undefined;
  const selected = section === undefined ? undefined : hits?.get(section);

  return (
    <TraceRow label="Brain">
      <TraceItems>
        {[...groups].map(([path, citations]) => {
          const label = redactSecrets(path.split(/[/\\]/).pop() || path);
          return citations.size ? (
            <button
              key={path}
              type="button"
              title={redactSecrets(path)}
              aria-expanded={file === path}
              aria-controls={id}
              className={`font-mono text-left wrap-anywhere tabular-nums ${traceLinkClass}`}
              onClick={() => { setFile(file === path ? undefined : path); setSection(undefined); }}
            >
              {label}{citations.size > 1 && ` ×${citations.size}`}
            </button>
          ) : <span key={path} title={redactSecrets(path)} className="font-mono tabular-nums">{label}</span>;
        })}
      </TraceItems>
      <div id={id} hidden={!file} className="mt-0.5">
        <TraceItems>
          {[...(hits ?? [])].map(([key, citation]) => (
            <button
              key={key}
              type="button"
              aria-expanded={key === section}
              aria-controls={`${id}-matches`}
              className={`text-left wrap-anywhere ${traceLinkClass}`}
              onClick={() => setSection(key === section ? undefined : key)}
            >
              {redactSecrets(citation.heading) || "Matched text"}
            </button>
          ))}
        </TraceItems>
        <ul id={`${id}-matches`} hidden={section === undefined} className="mt-0.5 space-y-1">
          {selected && (
            <li className="wrap-anywhere">
              <span className="text-muted">
                {selected.matchMode}{Number.isFinite(selected.score) && <> · <span className="font-mono tabular-nums" title={String(selected.score)}>{selected.score.toFixed(2)}</span></>}
              </span>
              {selected.snippet && <p className="text-secondary">{redactSecrets(collapseEmbeddedHomePaths(selected.snippet))}</p>}
            </li>
          )}
        </ul>
      </div>
    </TraceRow>
  );
}
