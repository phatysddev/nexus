import { Check, ChevronDown, Search, X } from "lucide-react";
import {
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { createPortal } from "react-dom";

export interface SelectOption {
  value: string;
  label: string;
  description?: string;
  badge?: string;
  icon?: ReactNode;
  dot?: "mint" | "amber" | "danger" | "muted";
  disabled?: boolean;
  mono?: boolean;
}

export interface SelectProps {
  value: string;
  onChange: (value: string) => void;
  options: SelectOption[];
  placeholder?: string;
  disabled?: boolean;
  ariaLabel?: string;
  id?: string;
  title?: string;
  size?: "sm" | "md";
  mono?: boolean;
  leadingIcon?: ReactNode;
  className?: string;
  align?: "left" | "right";
  searchable?: boolean;
  searchPlaceholder?: string;
}

const DOT_TONES = {
  mint: "bg-mint",
  amber: "bg-amber",
  danger: "bg-danger",
  muted: "bg-muted",
} as const;

export function Select({
  value,
  onChange,
  options,
  placeholder = "Select…",
  disabled = false,
  ariaLabel,
  id,
  title,
  size = "md",
  mono = false,
  leadingIcon,
  className = "",
  align = "left",
  searchable,
  searchPlaceholder = "Search...",
}: SelectProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(-1);
  const [coords, setCoords] = useState<{
    top: number;
    left: number;
    width: number;
    maxHeight: number;
    above: boolean;
  } | null>(null);

  const triggerRef = useRef<HTMLButtonElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const listboxId = useId();

  const showSearch = searchable ?? options.length >= 8;
  const selected = options.find((o) => o.value === value);

  const filteredOptions = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!showSearch || !q) return options;
    return options.filter((option) => {
      if (option.disabled) return false;
      return (
        option.label.toLowerCase().includes(q) ||
        option.value.toLowerCase().includes(q) ||
        (option.description?.toLowerCase().includes(q) ?? false) ||
        (option.badge?.toLowerCase().includes(q) ?? false)
      );
    });
  }, [options, query, showSearch]);

  const updatePosition = useCallback(() => {
    const trigger = triggerRef.current;
    if (!trigger) return;
    const rect = trigger.getBoundingClientRect();
    const margin = 8;
    const gap = 6;
    const maxCap = showSearch ? 300 : 260;
    const estHeight = Math.min(options.length * 42 + (showSearch ? 52 : 12), maxCap);
    const spaceBelow = window.innerHeight - rect.bottom - margin;
    const spaceAbove = rect.top - margin;
    const above = spaceBelow < estHeight && spaceAbove > spaceBelow;
    const minWidth = showSearch ? 240 : 180;
    const width = Math.min(
      Math.max(rect.width, minWidth),
      window.innerWidth - margin * 2,
    );
    const rawLeft = align === "right" ? rect.right - width : rect.left;
    const left = Math.max(
      margin,
      Math.min(rawLeft, window.innerWidth - width - margin),
    );
    const maxHeight = Math.max(
      140,
      Math.min(maxCap, (above ? spaceAbove : spaceBelow) - gap),
    );
    const top = above ? rect.top - gap : rect.bottom + gap;
    setCoords({ top, left, width, maxHeight, above });
  }, [align, options.length, showSearch]);

  useLayoutEffect(() => {
    if (!open) {
      setQuery("");
      return;
    }
    updatePosition();
    const idx = options.findIndex((o) => o.value === value && !o.disabled);
    const fallback = options.findIndex((o) => !o.disabled);
    setActiveIndex(idx >= 0 ? idx : fallback);
    if (showSearch) {
      requestAnimationFrame(() => searchInputRef.current?.focus());
    }
  }, [open, options, showSearch, updatePosition, value]);

  useEffect(() => {
    if (!open || !showSearch) return;
    const idx = filteredOptions.findIndex((o) => !o.disabled);
    setActiveIndex(idx);
  }, [filteredOptions, open, query, showSearch]);

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      const target = event.target as Node;
      if (triggerRef.current?.contains(target)) return;
      if (listRef.current?.contains(target)) return;
      setOpen(false);
    }
    function onResize() {
      updatePosition();
    }
    function onScroll(event: Event) {
      if (listRef.current?.contains(event.target as Node)) return;
      updatePosition();
    }
    document.addEventListener("pointerdown", onPointerDown);
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [open, updatePosition]);

  useEffect(() => {
    if (!open || activeIndex < 0) return;
    const item = listRef.current?.querySelector<HTMLElement>(
      `[data-option-index="${activeIndex}"]`,
    );
    item?.scrollIntoView({ block: "nearest" });
  }, [open, activeIndex]);

  function moveActive(dir: 1 | -1) {
    if (filteredOptions.length === 0) return;
    let next = activeIndex;
    for (let i = 0; i < filteredOptions.length; i += 1) {
      next = (next + dir + filteredOptions.length) % filteredOptions.length;
      if (!filteredOptions[next]?.disabled) {
        setActiveIndex(next);
        return;
      }
    }
  }

  function handleSelect(option: SelectOption) {
    if (option.disabled) return;
    onChange(option.value);
    setOpen(false);
    setQuery("");
    triggerRef.current?.focus();
  }

  function handleSearchKeyDown(event: ReactKeyboardEvent<HTMLInputElement>) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      if (query) {
        setQuery("");
      } else {
        setOpen(false);
        triggerRef.current?.focus();
      }
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      moveActive(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      moveActive(-1);
    } else if (event.key === "Enter") {
      event.preventDefault();
      const target = filteredOptions[activeIndex];
      if (target) handleSelect(target);
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  }

  function handleKeyDown(event: ReactKeyboardEvent<HTMLButtonElement>) {
    if (disabled) return;
    if (!open) {
      if (
        event.key === "ArrowDown" ||
        event.key === "ArrowUp" ||
        event.key === "Enter" ||
        event.key === " "
      ) {
        event.preventDefault();
        setOpen(true);
      }
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      setOpen(false);
      triggerRef.current?.focus();
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      moveActive(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      moveActive(-1);
    } else if (event.key === "Home") {
      event.preventDefault();
      const first = filteredOptions.findIndex((o) => !o.disabled);
      if (first >= 0) setActiveIndex(first);
    } else if (event.key === "End") {
      event.preventDefault();
      for (let i = filteredOptions.length - 1; i >= 0; i -= 1) {
        if (!filteredOptions[i]?.disabled) {
          setActiveIndex(i);
          break;
        }
      }
    } else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      const target = filteredOptions[activeIndex];
      if (target) handleSelect(target);
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  }

  const sizeClass = size === "sm" ? "h-8 px-2.5 text-xs" : "h-9 px-3 text-xs";
  const displayDot = selected?.dot;
  const displayIcon = leadingIcon ?? selected?.icon;

  return (
    <>
      <button
        ref={triggerRef}
        id={id}
        type="button"
        role="combobox"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={open ? listboxId : undefined}
        aria-label={ariaLabel}
        title={title}
        disabled={disabled}
        onClick={() => !disabled && setOpen((prev) => !prev)}
        onKeyDown={handleKeyDown}
        className={`group flex w-full items-center justify-between gap-2 rounded-lg border bg-surface-recessed text-left transition-colors duration-150 ease-tactile focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-1 disabled:cursor-not-allowed disabled:opacity-50 ${sizeClass} ${
          open
            ? "border-mint/50 text-primary"
            : "border-border-subtle text-primary hover:border-border-strong"
        } ${className}`}
      >
        <span className="flex min-w-0 flex-1 items-center gap-2">
          {displayIcon && (
            <span className="shrink-0 text-muted">{displayIcon}</span>
          )}
          {displayDot && !displayIcon && (
            <span
              className={`h-1.5 w-1.5 shrink-0 rounded-full ${DOT_TONES[displayDot]}`}
            />
          )}
          <span
            className={`truncate ${
              selected ? "text-primary" : "text-muted"
            } ${mono || selected?.mono ? "font-mono" : ""}`}
          >
            {selected ? selected.label : placeholder}
          </span>
        </span>
        <span className="flex shrink-0 items-center gap-1.5">
          {selected?.badge && (
            <span className="rounded bg-surface-elevated px-1.5 py-0.5 font-mono text-[10px] leading-none text-muted">
              {selected.badge}
            </span>
          )}
          <ChevronDown
            className={`h-3.5 w-3.5 text-muted transition-transform duration-150 ease-tactile ${
              open ? "rotate-180 text-primary" : "group-hover:text-secondary"
            }`}
            strokeWidth={1.75}
          />
        </span>
      </button>

      {open &&
        coords &&
        typeof document !== "undefined" &&
        createPortal(
          <div
            ref={listRef}
            id={listboxId}
            role="listbox"
            data-nexus-portal="select"
            aria-label={ariaLabel}
            style={{
              position: "fixed",
              left: `${coords.left}px`,
              width: `${coords.width}px`,
              maxHeight: `${coords.maxHeight}px`,
              ...(coords.above
                ? { bottom: `${window.innerHeight - coords.top}px` }
                : { top: `${coords.top}px` }),
            }}
            className="popover-surface z-[100] overflow-y-auto rounded-xl border border-border-subtle p-1"
          >
            {showSearch && (
              <div className="sticky top-0 z-10 -mx-1 -mt-1 mb-1 border-b border-border-subtle bg-surface/95 px-1.5 py-1.5 backdrop-blur-xs">
                <div className="flex h-7 items-center gap-1.5 rounded-lg border border-border-subtle bg-surface-recessed px-2 focus-within:border-border-strong">
                  <Search
                    className="h-3.5 w-3.5 shrink-0 text-muted"
                    strokeWidth={1.75}
                  />
                  <input
                    ref={searchInputRef}
                    type="text"
                    value={query}
                    onChange={(event) => setQuery(event.target.value)}
                    onKeyDown={handleSearchKeyDown}
                    placeholder={searchPlaceholder}
                    aria-label={searchPlaceholder}
                    className="min-w-0 flex-1 bg-transparent text-xs text-primary placeholder:text-muted outline-none"
                  />
                  {query && (
                    <button
                      type="button"
                      onMouseDown={(event) => event.preventDefault()}
                      onClick={() => {
                        setQuery("");
                        searchInputRef.current?.focus();
                      }}
                      aria-label="Clear search"
                      className="rounded-full p-0.5 text-muted hover:text-primary"
                    >
                      <X className="h-3 w-3" strokeWidth={1.75} />
                    </button>
                  )}
                </div>
              </div>
            )}

            {filteredOptions.length === 0 ? (
              <div className="px-2.5 py-2 text-xs text-muted">
                {query.trim() ? "No matching options" : "No options"}
              </div>
            ) : (
              filteredOptions.map((option, index) => {
                const isSelected = option.value === value;
                const isActive = index === activeIndex;
                return (
                  <button
                    key={`${option.value}-${index}`}
                    type="button"
                    role="option"
                    data-option-index={index}
                    aria-selected={isSelected}
                    disabled={option.disabled}
                    onMouseEnter={() =>
                      !option.disabled && setActiveIndex(index)
                    }
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => handleSelect(option)}
                    className={`relative flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${
                      isSelected
                        ? "bg-mint-bg text-primary"
                        : isActive
                          ? "bg-surface-elevated text-primary"
                          : "text-secondary hover:bg-surface-elevated hover:text-primary"
                    }`}
                  >
                    {isSelected && (
                      <span
                        aria-hidden="true"
                        className="absolute bottom-1.5 left-0 top-1.5 w-[2px] rounded-full bg-mint"
                      />
                    )}
                    <span className="flex min-w-0 flex-1 items-center gap-2 pl-0.5">
                      {option.icon && (
                        <span className="shrink-0 text-muted">
                          {option.icon}
                        </span>
                      )}
                      {option.dot && !option.icon && (
                        <span
                          className={`h-1.5 w-1.5 shrink-0 rounded-full ${DOT_TONES[option.dot]}`}
                        />
                      )}
                      <span className="min-w-0 flex-1">
                        <span
                          className={`block truncate font-medium ${
                            mono || option.mono ? "font-mono text-[11.5px]" : ""
                          }`}
                        >
                          {option.label}
                        </span>
                        {option.description && (
                          <span className="mt-0.5 block truncate font-mono text-[10.5px] text-muted">
                            {option.description}
                          </span>
                        )}
                      </span>
                    </span>
                    <span className="flex shrink-0 items-center gap-1.5">
                      {option.badge && (
                        <span className="rounded bg-surface-recessed px-1.5 py-0.5 font-mono text-[10px] leading-none text-muted">
                          {option.badge}
                        </span>
                      )}
                      {isSelected && (
                        <Check
                          className="h-3.5 w-3.5 shrink-0 text-mint"
                          strokeWidth={1.75}
                        />
                      )}
                    </span>
                  </button>
                );
              })
            )}
          </div>,
          triggerRef.current?.closest("dialog[open]") ?? document.body,
        )}
    </>
  );
}
