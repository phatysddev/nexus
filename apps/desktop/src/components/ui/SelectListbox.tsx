import { Check, Search, X } from "lucide-react";
import {
  type KeyboardEvent as ReactKeyboardEvent,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import type { SelectOption } from "./Select";

export const SELECT_DOT_TONES = {
  mint: "bg-mint",
  amber: "bg-amber",
  danger: "bg-danger",
  muted: "bg-muted",
} as const;

export interface SelectCoords {
  top: number;
  left: number;
  width: number;
  maxHeight: number;
  above: boolean;
}

export interface SelectListboxProps {
  portalContainer: HTMLElement;
  popupRef: RefObject<HTMLDivElement | null>;
  listRef: RefObject<HTMLDivElement | null>;
  searchInputRef: RefObject<HTMLInputElement | null>;
  listboxId: string;
  ariaLabel?: string;
  coords: SelectCoords;
  showSearch: boolean;
  searchPlaceholder: string;
  query: string;
  onQueryChange: (query: string) => void;
  onSearchKeyDown: (event: ReactKeyboardEvent<HTMLInputElement>) => void;
  onListboxKeyDown: (event: ReactKeyboardEvent<HTMLDivElement>) => void;
  options: SelectOption[];
  selectedValue: string;
  activeIndex: number;
  activeOptionId?: string;
  mono: boolean;
  onActiveIndexChange: (index: number) => void;
  onSelect: (option: SelectOption) => void;
}

export function resolveSelectPortalContainer(
  trigger: HTMLElement | null,
): HTMLElement {
  return (
    trigger?.closest<HTMLElement>(
      'dialog[open], [role="dialog"][aria-modal="true"]',
    ) ?? document.body
  );
}

export function SelectListbox({
  portalContainer,
  popupRef,
  listRef,
  searchInputRef,
  listboxId,
  ariaLabel,
  coords,
  showSearch,
  searchPlaceholder,
  query,
  onQueryChange,
  onSearchKeyDown,
  onListboxKeyDown,
  options,
  selectedValue,
  activeIndex,
  activeOptionId,
  mono,
  onActiveIndexChange,
  onSelect,
}: SelectListboxProps) {
  return createPortal(
    <div
      ref={popupRef}
      data-nexus-portal="select"
      style={{
        position: "fixed",
        left: `${coords.left}px`,
        width: `${coords.width}px`,
        maxHeight: `${coords.maxHeight}px`,
        ...(coords.above
          ? { bottom: `${window.innerHeight - coords.top}px` }
          : { top: `${coords.top}px` }),
      }}
      className="popover-surface z-[100] flex flex-col overflow-hidden rounded-xl border border-border-subtle"
    >
      {showSearch && (
        <div className="shrink-0 border-b border-border-subtle bg-surface/95 px-1.5 py-1.5 backdrop-blur-xs">
          <div className="flex h-7 items-center gap-1.5 rounded-lg border border-border-subtle bg-surface-recessed px-2 focus-within:border-border-strong">
            <Search
              aria-hidden="true"
              className="h-3.5 w-3.5 shrink-0 text-muted"
              strokeWidth={1.75}
            />
            <input
              ref={searchInputRef}
              type="text"
              role="combobox"
              aria-autocomplete="list"
              aria-expanded={true}
              aria-controls={listboxId}
              aria-activedescendant={activeOptionId}
              value={query}
              onChange={(event) => onQueryChange(event.target.value)}
              onKeyDown={onSearchKeyDown}
              placeholder={searchPlaceholder}
              aria-label={searchPlaceholder}
              className="min-w-0 flex-1 bg-transparent text-xs text-primary placeholder:text-muted outline-none"
            />
            {query && (
              <button
                type="button"
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => {
                  onQueryChange("");
                  searchInputRef.current?.focus();
                }}
                aria-label="Clear search"
                className="rounded-full p-0.5 text-muted hover:text-primary"
              >
                <X aria-hidden="true" className="h-3 w-3" strokeWidth={1.75} />
              </button>
            )}
          </div>
        </div>
      )}

      <div
        ref={listRef}
        id={listboxId}
        role="listbox"
        aria-label={ariaLabel}
        tabIndex={-1}
        onKeyDown={onListboxKeyDown}
        className="min-h-0 flex-1 overflow-y-auto p-1 outline-none"
      >
        {options.map((option, index) => {
          const isSelected = option.value === selectedValue;
          const isActive = index === activeIndex;
          const optionId = `${listboxId}-option-${index}`;
          const descId = option.description
            ? `${optionId}-description`
            : undefined;
          return (
            <div
              key={`${option.value}-${index}`}
              id={optionId}
              role="option"
              tabIndex={-1}
              data-option-index={index}
              aria-selected={isSelected}
              aria-disabled={option.disabled || undefined}
              aria-label={option.label}
              aria-describedby={descId}
              onMouseEnter={() => !option.disabled && onActiveIndexChange(index)}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => onSelect(option)}
              className={`relative flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition-colors ${
                option.disabled ? "cursor-not-allowed opacity-45" : "cursor-pointer"
              } ${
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
                  <span aria-hidden="true" className="shrink-0 text-muted">
                    {option.icon}
                  </span>
                )}
                {option.dot && !option.icon && (
                  <span
                    aria-hidden="true"
                    className={`h-1.5 w-1.5 shrink-0 rounded-full ${SELECT_DOT_TONES[option.dot]}`}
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
                    <span
                      id={descId}
                      className="mt-0.5 block truncate font-mono text-[10.5px] text-muted"
                    >
                      {option.description}
                    </span>
                  )}
                </span>
              </span>
              <span className="flex shrink-0 items-center gap-1.5">
                {option.badge && (
                  <span
                    aria-hidden="true"
                    className="rounded bg-surface-recessed px-1.5 py-0.5 font-mono text-[10px] leading-none text-muted"
                  >
                    {option.badge}
                  </span>
                )}
                {isSelected && (
                  <Check
                    aria-hidden="true"
                    className="h-3.5 w-3.5 shrink-0 text-mint"
                    strokeWidth={1.75}
                  />
                )}
              </span>
            </div>
          );
        })}
      </div>

      {options.length === 0 && (
        <div role="status" className="px-3 pb-2.5 pt-1 text-xs text-muted">
          {query.trim() ? "No matching options" : "No options"}
        </div>
      )}
    </div>,
    portalContainer,
  );
}
