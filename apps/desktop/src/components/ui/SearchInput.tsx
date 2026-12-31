import { LoaderCircle, Search, X } from "lucide-react";
import { useEffect, useRef } from "react";
import { Keycap } from "./Keycap";

interface SearchInputProps {
  label: string;
  value: string;
  onChange: (value: string) => void;
  widthClassName: string;
  busy?: boolean;
  focusOnSlash?: boolean;
  blurOnEscape?: boolean;
  pill?: boolean;
}

export function SearchInput({
  label, value, onChange, widthClassName, busy, focusOnSlash = true, blurOnEscape = false, pill = false,
}: SearchInputProps) {
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!focusOnSlash) return;
    function focusSearch(event: KeyboardEvent) {
      if (event.key !== "/" || event.ctrlKey || event.metaKey || event.altKey || event.defaultPrevented || event.isComposing) return;
      if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable], details[open], dialog, [role='dialog']")) return;
      event.preventDefault();
      input.current?.focus();
    }
    window.addEventListener("keydown", focusSearch);
    return () => window.removeEventListener("keydown", focusSearch);
  }, [focusOnSlash]);

  function clearSearch() {
    onChange("");
    input.current?.focus();
  }

  return (
    <div
      className={`flex h-8 min-w-0 items-center gap-1.5 border border-border-subtle bg-surface-recessed transition-[width] duration-150 focus-within:border-mint/50 ${
        pill ? "rounded-full px-3" : "rounded-lg px-2.5"
      } ${widthClassName}`}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.preventDefault();
        event.stopPropagation();
        if (blurOnEscape) {
          onChange("");
          input.current?.blur();
        } else {
          clearSearch();
        }
      }}
    >
      {busy ? (
        <LoaderCircle className="size-3.5 shrink-0 animate-spin text-mint motion-reduce:animate-none" strokeWidth={1.75} />
      ) : (
        <Search className="size-3.5 shrink-0 text-muted" strokeWidth={1.75} />
      )}
      <input
        ref={input}
        aria-label={label}
        aria-keyshortcuts={focusOnSlash ? "/" : undefined}
        placeholder={`${label}…`}
        value={value}
        onChange={(event) => onChange(event.target.value)}
        className="min-w-0 flex-1 bg-transparent text-xs text-primary outline-none placeholder:text-muted"
      />
      {value ? (
        <button
          type="button"
          aria-label="Clear search"
          onClick={clearSearch}
          className={`grid size-5 shrink-0 place-items-center text-muted hover:bg-surface-elevated hover:text-primary ${
            pill ? "rounded-full" : "rounded-md"
          }`}
        >
          <X className="size-3.5" strokeWidth={1.75} />
        </button>
      ) : focusOnSlash && <Keycap className="shrink-0">/</Keycap>}
    </div>
  );
}
