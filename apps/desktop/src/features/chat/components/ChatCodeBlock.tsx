import { useEffect, useMemo, useRef, useState } from "react";
import { Check, Copy, WrapText } from "lucide-react";
import { useToast } from "../../../app/ToastProvider";
import {
  isHighlightableLanguage,
  normalizeLanguage,
  tokenizeCode,
  type CodeTokenType,
} from "./codeTokenizer";

const TOKEN_CLASSES: Record<CodeTokenType, string> = {
  plain: "",
  keyword: "text-[var(--syntax-keyword)]",
  string: "text-[var(--syntax-string)]",
  number: "text-[var(--syntax-number)]",
  type: "text-[var(--syntax-type)]",
  fn: "text-[var(--syntax-fn)]",
  comment: "italic text-[var(--syntax-comment)]",
  punctuation: "text-[var(--syntax-punctuation)]",
};

const ACTION_BTN =
  "inline-flex h-6 w-6 items-center justify-center rounded-md transition-colors hover:bg-[var(--bg-surface)] focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)]";

export function ChatCodeBlock({ code, language }: { code: string; language?: string }) {
  const toast = useToast();
  const [wrapped, setWrapped] = useState(false);
  const [copied, setCopied] = useState(false);
  const timerRef = useRef<number | undefined>(undefined);

  const normalizedLang = normalizeLanguage(language);
  const displayLang = normalizedLang ?? "text";
  const allowHighlight = code.length <= 16_384 && !code.split("\n").some(line => line.length > 2048);
  const isDiff = allowHighlight && displayLang === "diff";
  const canHighlight = allowHighlight && !isDiff && isHighlightableLanguage(normalizedLang);

  const tokens = useMemo(
    () => (canHighlight ? tokenizeCode(code, normalizedLang) : null),
    [canHighlight, code, normalizedLang],
  );

  useEffect(() => {
    return () => {
      if (timerRef.current !== undefined) window.clearTimeout(timerRef.current);
    };
  }, []);

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      if (timerRef.current !== undefined) window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => {
        setCopied(false);
        timerRef.current = undefined;
      }, 1500);
      toast.success("Copied to clipboard");
    } catch {
      toast.error("Could not copy code");
    }
  }

  return (
    <div className="my-3.5 min-w-0 max-w-full overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--surface-recessed)]">
      <div className="flex h-8 items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-surface)]/45 px-3">
        <span className="select-none font-mono text-[0.6875rem] text-[var(--text-muted)]">
          {displayLang}
        </span>
        <div className="flex items-center gap-1">
          <button
            type="button"
            aria-label={wrapped ? "Disable line wrap" : "Wrap long lines"}
            aria-pressed={wrapped}
            title={wrapped ? "Disable line wrap" : "Wrap long lines"}
            onClick={() => setWrapped((prev) => !prev)}
            className={`${ACTION_BTN} ${
              wrapped
                ? "text-[var(--accent-mint)]"
                : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            }`}
          >
            <WrapText aria-hidden="true" size={13} strokeWidth={1.75} />
          </button>
          <button
            type="button"
            aria-label={copied ? "Copied" : "Copy code"}
            title={copied ? "Copied" : "Copy code"}
            onClick={() => void handleCopy()}
            className={`${ACTION_BTN} ${
              copied
                ? "text-[var(--accent-mint)]"
                : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"
            }`}
          >
            {copied ? (
              <Check aria-hidden="true" size={13} strokeWidth={1.75} />
            ) : (
              <Copy aria-hidden="true" size={13} strokeWidth={1.75} />
            )}
            <span role="status" className="sr-only">
              {copied ? "Copied to clipboard" : ""}
            </span>
          </button>
        </div>
      </div>
      <pre
        tabIndex={0}
        aria-label={isDiff ? "Unified diff" : `${displayLang} code block`}
        className={`px-4 py-3.5 font-mono text-[0.78125rem] leading-[1.65] tabular-nums ${
          wrapped
            ? "overflow-x-hidden whitespace-pre-wrap wrap-anywhere"
            : "overflow-x-auto whitespace-pre"
        }`}
      >
        {isDiff ? (
          <code className="block">
            {code.split("\n").map((line, index) => {
              const lineClass = line.startsWith("+") && !line.startsWith("+++")
                ? "bg-[var(--accent-mint-bg)] text-[var(--accent-mint)]"
                : line.startsWith("-") && !line.startsWith("---")
                  ? "bg-[var(--status-danger-bg)] text-[var(--status-danger)]"
                  : line.startsWith("@@")
                    ? "text-[var(--syntax-type)]"
                    : "text-[var(--text-secondary)]";
              return (
                <span key={index} className={`-mx-4 block px-4 ${lineClass}`}>
                  {line || " "}
                </span>
              );
            })}
          </code>
        ) : tokens ? (
          <code className="block text-[var(--text-primary)]">
            {tokens.map((token, index) =>
              token.type === "plain" ? (
                token.value
              ) : (
                <span key={index} className={TOKEN_CLASSES[token.type]}>
                  {token.value}
                </span>
              ),
            )}
          </code>
        ) : (
          <code className="block text-[var(--text-secondary)]">{code}</code>
        )}
      </pre>
    </div>
  );
}
