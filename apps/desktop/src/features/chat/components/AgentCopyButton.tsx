import { useEffect, useState } from "react";
import { Check, Copy } from "lucide-react";
import { traceLinkClass } from "./AgentTraceRow";

export const agentActionClass =
  "inline-flex size-7 shrink-0 items-center justify-center rounded-md text-muted outline-offset-2 transition-colors hover:text-primary focus-visible:outline-2 focus-visible:outline-mint disabled:opacity-50";

export function AgentCopyButton({ text, label, inlineLabel }: { text: string; label: string; inlineLabel?: string }) {
  const [feedback, setFeedback] = useState<"Copied" | "Copy failed">();

  useEffect(() => {
    if (!feedback) return;
    const timer = window.setTimeout(() => setFeedback(undefined), 1800);
    return () => window.clearTimeout(timer);
  }, [feedback]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      setFeedback("Copied");
    } catch {
      setFeedback("Copy failed");
    }
  }

  return (
    <button
      type="button"
      className={inlineLabel ? `font-mono text-left wrap-anywhere tabular-nums ${traceLinkClass}` : agentActionClass}
      title={feedback ?? (inlineLabel ? `${label} ${inlineLabel}` : label)}
      aria-label={feedback === "Copied" ? "Copied" : label}
      onClick={() => void copy()}
    >
      {inlineLabel ?? (feedback !== "Copied" && <Copy aria-hidden="true" size={14} strokeWidth={1.75} />)}
      {feedback === "Copied" && <Check aria-hidden="true" className={inlineLabel ? "ml-1 inline text-mint" : "text-mint"} size={inlineLabel ? 11 : 14} strokeWidth={1.75} />}
      <span role="status" className="sr-only">{feedback}</span>
    </button>
  );
}
