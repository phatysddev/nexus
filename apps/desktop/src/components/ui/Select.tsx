import { ChevronDown } from "lucide-react";
import type { ReactNode } from "react";
import {
  resolveSelectPortalContainer,
  SELECT_DOT_TONES,
  SelectListbox,
} from "./SelectListbox";
import { useSelectDropdown } from "./useSelectDropdown";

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
  const showSearch = searchable ?? options.length >= 8;
  const selected = options.find((o) => o.value === value);
  const dropdown = useSelectDropdown({
    value,
    onChange,
    options,
    disabled,
    align,
    showSearch,
  });

  const sizeClass = size === "sm" ? "h-8 px-2.5 text-xs" : "h-9 px-3 text-xs";
  const widthClass = /\b(?:[a-z0-9-]+:)?w-/.test(className) ? "shrink-0" : "w-full";
  const displayDot = selected?.dot;
  const displayIcon = leadingIcon ?? selected?.icon;

  return (
    <>
      <button
        ref={dropdown.triggerRef}
        id={id}
        type="button"
        role="combobox"
        aria-haspopup="listbox"
        aria-expanded={dropdown.open}
        aria-controls={dropdown.open ? dropdown.listboxId : undefined}
        aria-activedescendant={
          dropdown.open && !showSearch ? dropdown.activeOptionId : undefined
        }
        aria-label={ariaLabel}
        title={title}
        disabled={disabled}
        onClick={() => !disabled && dropdown.setOpen((prev) => !prev)}
        onKeyDown={dropdown.handleTriggerKeyDown}
        className={`group flex ${widthClass} items-center justify-between gap-2 rounded-lg border bg-surface-recessed text-left transition-colors duration-150 ease-tactile focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-1 disabled:cursor-not-allowed disabled:opacity-50 ${sizeClass} ${
          dropdown.open
            ? "border-mint/50 text-primary"
            : "border-border-subtle text-primary hover:border-border-strong"
        } ${className}`}
      >
        <span className="flex min-w-0 flex-1 items-center gap-2">
          {displayIcon && (
            <span aria-hidden="true" className="shrink-0 text-muted">
              {displayIcon}
            </span>
          )}
          {displayDot && !displayIcon && (
            <span
              aria-hidden="true"
              className={`h-1.5 w-1.5 shrink-0 rounded-full ${SELECT_DOT_TONES[displayDot]}`}
            />
          )}
          <span
            className={`truncate ${selected ? "text-primary" : "text-muted"} ${
              mono || selected?.mono ? "font-mono" : ""
            }`}
          >
            {selected ? selected.label : placeholder}
          </span>
        </span>
        <span className="flex shrink-0 items-center gap-1.5">
          {selected?.badge && (
            <span
              aria-hidden="true"
              className="rounded bg-surface-elevated px-1.5 py-0.5 font-mono text-[10px] leading-none text-muted"
            >
              {selected.badge}
            </span>
          )}
          <ChevronDown
            aria-hidden="true"
            className={`h-3.5 w-3.5 text-muted transition-transform duration-150 ease-tactile ${
              dropdown.open ? "rotate-180 text-primary" : "group-hover:text-secondary"
            }`}
            strokeWidth={1.75}
          />
        </span>
      </button>

      {dropdown.open && dropdown.coords && typeof document !== "undefined" && (
        <SelectListbox
          portalContainer={resolveSelectPortalContainer(dropdown.triggerRef.current)}
          popupRef={dropdown.popupRef}
          listRef={dropdown.listRef}
          searchInputRef={dropdown.searchInputRef}
          listboxId={dropdown.listboxId}
          ariaLabel={ariaLabel}
          coords={dropdown.coords}
          showSearch={showSearch}
          searchPlaceholder={searchPlaceholder}
          query={dropdown.query}
          onQueryChange={dropdown.setQuery}
          onSearchKeyDown={(event) => dropdown.handleNavigationKey(event, false)}
          onListboxKeyDown={(event) => dropdown.handleNavigationKey(event, true)}
          options={dropdown.filteredOptions}
          selectedValue={value}
          activeIndex={dropdown.activeIndex}
          activeOptionId={dropdown.activeOptionId}
          mono={mono}
          onActiveIndexChange={dropdown.setActiveIndex}
          onSelect={dropdown.handleSelect}
        />
      )}
    </>
  );
}
