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
              className="inline-flex items-center gap-1.5 rounded-full border border-mint/30 bg-mint-bg px-2.5 py-0.5 text-[11px] font-medium text-mint"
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
