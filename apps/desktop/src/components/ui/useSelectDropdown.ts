import {
  type KeyboardEvent as ReactKeyboardEvent,
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import type { SelectOption } from "./Select";
import type { SelectCoords } from "./SelectListbox";

function findEdgeOptionIndex(options: SelectOption[], fromEnd: boolean): number {
  if (!fromEnd) return options.findIndex((option) => !option.disabled);
  for (let i = options.length - 1; i >= 0; i -= 1) {
    if (!options[i]?.disabled) return i;
  }
  return -1;
}

function computeSelectCoords(
  trigger: HTMLElement,
  optionCount: number,
  align: "left" | "right",
  showSearch: boolean,
): SelectCoords {
  const rect = trigger.getBoundingClientRect();
  const margin = 8;
  const gap = 6;
  const maxCap = showSearch ? 300 : 260;
  const estHeight = Math.min(optionCount * 42 + (showSearch ? 52 : 12), maxCap);
  const spaceBelow = window.innerHeight - rect.bottom - margin;
  const spaceAbove = rect.top - margin;
  const above = spaceBelow < estHeight && spaceAbove > spaceBelow;
  const minWidth = showSearch ? 240 : 180;
  const width = Math.min(Math.max(rect.width, minWidth), window.innerWidth - margin * 2);
  const rawLeft = align === "right" ? rect.right - width : rect.left;
  const left = Math.max(margin, Math.min(rawLeft, window.innerWidth - width - margin));
  const maxHeight = Math.max(140, Math.min(maxCap, (above ? spaceAbove : spaceBelow) - gap));
  return { top: above ? rect.top - gap : rect.bottom + gap, left, width, maxHeight, above };
}

interface UseSelectDropdownArgs {
  value: string;
  onChange: (value: string) => void;
  options: SelectOption[];
  disabled: boolean;
  align: "left" | "right";
  showSearch: boolean;
}

export function useSelectDropdown({
  value,
  onChange,
  options,
  disabled,
  align,
  showSearch,
}: UseSelectDropdownArgs) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(-1);
  const [coords, setCoords] = useState<SelectCoords | null>(null);

  const triggerRef = useRef<HTMLButtonElement>(null);
  const popupRef = useRef<HTMLDivElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const listboxId = useId();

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

  const activeOptionId =
    open &&
    activeIndex >= 0 &&
    activeIndex < filteredOptions.length &&
    !filteredOptions[activeIndex]?.disabled
      ? `${listboxId}-option-${activeIndex}`
      : undefined;

  const updatePosition = useCallback(() => {
    if (!triggerRef.current) return;
    setCoords(
      computeSelectCoords(triggerRef.current, options.length, align, showSearch),
    );
  }, [align, options.length, showSearch]);

  useEffect(() => {
    if (disabled && open) setOpen(false);
  }, [disabled, open]);

  useLayoutEffect(() => {
    if (!open) {
      setQuery("");
      setCoords(null);
      return;
    }
    updatePosition();
    const idx = options.findIndex((o) => o.value === value && !o.disabled);
    setActiveIndex(idx >= 0 ? idx : findEdgeOptionIndex(options, false));
    if (showSearch) requestAnimationFrame(() => searchInputRef.current?.focus());
  }, [open, options, showSearch, updatePosition, value]);

  useEffect(() => {
    if (!open || !showSearch) return;
    setActiveIndex(findEdgeOptionIndex(filteredOptions, false));
  }, [filteredOptions, open, query, showSearch]);

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: PointerEvent) {
      const target = event.target as Node;
      if (triggerRef.current?.contains(target) || popupRef.current?.contains(target)) {
        return;
      }
      setOpen(false);
    }
    function onScroll(event: Event) {
      if (popupRef.current?.contains(event.target as Node)) return;
      updatePosition();
    }
    function onEscapeCapture(event: KeyboardEvent) {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      event.stopImmediatePropagation();
      if (showSearch && query) {
        setQuery("");
        searchInputRef.current?.focus();
      } else {
        setOpen(false);
        triggerRef.current?.focus();
      }
    }
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onEscapeCapture, true);
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", onScroll, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onEscapeCapture, true);
      window.removeEventListener("resize", updatePosition);
      window.removeEventListener("scroll", onScroll, true);
    };
  }, [open, query, showSearch, updatePosition]);

  useEffect(() => {
    if (!open || activeIndex < 0) return;
    listRef.current
      ?.querySelector<HTMLElement>(`[data-option-index="${activeIndex}"]`)
      ?.scrollIntoView({ block: "nearest" });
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

  function handleNavigationKey(
    event: ReactKeyboardEvent<HTMLElement>,
    allowSpaceSelect: boolean,
  ) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      moveActive(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      moveActive(-1);
    } else if (event.key === "Home" && allowSpaceSelect) {
      event.preventDefault();
      const first = findEdgeOptionIndex(filteredOptions, false);
      if (first >= 0) setActiveIndex(first);
    } else if (event.key === "End" && allowSpaceSelect) {
      event.preventDefault();
      const last = findEdgeOptionIndex(filteredOptions, true);
      if (last >= 0) setActiveIndex(last);
    } else if (event.key === "Enter" || (allowSpaceSelect && event.key === " ")) {
      event.preventDefault();
      const target = filteredOptions[activeIndex];
      if (target) handleSelect(target);
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  }

  function handleTriggerKeyDown(event: ReactKeyboardEvent<HTMLButtonElement>) {
    if (disabled) return;
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(event.key)) {
        event.preventDefault();
        setOpen(true);
      }
      return;
    }
    handleNavigationKey(event, true);
  }

  return {
    open,
    setOpen,
    query,
    setQuery,
    activeIndex,
    setActiveIndex,
    coords,
    triggerRef,
    popupRef,
    listRef,
    searchInputRef,
    listboxId,
    filteredOptions,
    activeOptionId,
    handleSelect,
    handleNavigationKey,
    handleTriggerKeyDown,
  };
}
