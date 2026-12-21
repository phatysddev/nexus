import { Mail } from "lucide-react";
import { type UiMessage } from "../chat";

export function CitationChips({ msg }: { msg: UiMessage }) {
  return (
    <>
      {msg.citations && msg.citations.length > 0 && (
        <div className="mt-3 flex flex-wrap items-center gap-1.5">
          {msg.citations.map((cit) => (
            <span
              key={`${cit.serverId}-${cit.label}`}
              className="inline-flex items-center gap-1.5 text-[11px] text-secondary"
            >
              <Mail className="h-3 w-3" strokeWidth={1.75} />
              <span>
                {cit.label} · {cit.count} sources
              </span>
            </span>
          ))}
        </div>
      )}
    </>
  );
}
