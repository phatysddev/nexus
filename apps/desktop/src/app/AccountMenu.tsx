import {
  Activity, ChevronsUpDown, Cpu, type LucideIcon, Plug,
  Settings, ShieldCheck, SlidersHorizontal, User,
} from "lucide-react";
import { type ReactNode, useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Keycap } from "../components/ui";
import type { SettingsSection } from "./routes";

export interface AccountMenuProps {
  displayName?: string;
  workspaceName?: string;
  avatarUrl?: string | null;
  runtimeOnline: boolean;
  showRuntimeWarningDot?: boolean;
  localOnlyActive: boolean;
  collapsed?: boolean;
  sidebarOpen?: boolean;
  onOpenSettings: (section?: SettingsSection) => void;
}

interface MenuEntry { label: string; icon: LucideIcon; section?: SettingsSection; title?: string; trailing?: ReactNode; }

const POPOVER_WIDTH = 236;
const MARGIN = 10;
const GAP = 8;
const isMacPlatform = () =>
  typeof navigator !== "undefined" && /mac|iphone|ipad|ipod/i.test(navigator.platform || navigator.userAgent);

function Avatar({ name, url, size, dot }: { name: string; url?: string | null; size: string; dot?: boolean }) {
  const initial = name.trim().charAt(0).toUpperCase() || "N";
  return (
    <span className={`relative inline-flex shrink-0 ${size}`}>
      {url ? (
        <img src={url} alt="" className="h-full w-full rounded-full border border-border-subtle object-cover" />
      ) : (
        <span className="flex h-full w-full items-center justify-center rounded-full border border-mint/35 bg-mint-bg text-[11px] font-semibold leading-none text-mint">{initial}</span>
      )}
      {dot && <span aria-hidden="true" title="Local runtime offline" className="absolute -bottom-0.5 -right-0.5 h-1.5 w-1.5 rounded-full bg-amber ring-2 ring-sidebar" />}
    </span>
  );
}

export function AccountMenu({
  displayName = "Local User",
  workspaceName = "Personal Workspace",
  avatarUrl,
  runtimeOnline,
  showRuntimeWarningDot = false,
  localOnlyActive,
  collapsed = false,
  sidebarOpen = true,
  onOpenSettings,
}: AccountMenuProps) {
  const [open, setOpen] = useState(false);
  const [coords, setCoords] = useState<{ left: number; bottom: number; width: number; maxHeight: number } | null>(null);
  const menuId = useId();
  const triggerRef = useRef<HTMLButtonElement>(null);
  const popoverRef = useRef<HTMLDivElement>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const initialFocusIndex = useRef(0);
  const runtimeTooltip = runtimeOnline ? "Local runtime · Running" : "Local runtime · Offline";
  const shortcutLabel = isMacPlatform() ? "⌘," : "Ctrl+,";

  const groups: MenuEntry[][] = [
    [
      { label: "Profile", icon: User, section: "profile" },
      { label: "Models & Providers", icon: Cpu, section: "models" },
      { label: "Plugins & Connections", icon: Plug, section: "plugins" },
      {
        label: "Runtime", icon: Activity, section: "runtime", title: runtimeTooltip,
        trailing: (<><span aria-hidden="true" title={runtimeTooltip} className={`h-2 w-2 shrink-0 rounded-full ${runtimeOnline ? "bg-mint" : "bg-amber"}`} /><span className="sr-only">{runtimeOnline ? "Running" : "Offline"}</span></>),
      },
    ],
    [
      {
        label: "Privacy & Permissions", icon: ShieldCheck, section: "privacy",
        trailing: localOnlyActive ? <span className="shrink-0 rounded-md border border-border-subtle bg-surface-recessed px-1.5 py-0.5 text-[10px] font-medium leading-none text-muted">Local-only</span> : undefined,
      },
      { label: "Preferences", icon: SlidersHorizontal, section: "preferences" },
    ],
    [{ label: "Settings", icon: Settings, trailing: <Keycap>{shortcutLabel}</Keycap> }],
  ];

  const closeMenu = useCallback((restoreFocus = false) => {
    setOpen(false);
    if (restoreFocus) triggerRef.current?.focus();
  }, []);

  const updatePosition = useCallback(() => {
    const rect = triggerRef.current?.getBoundingClientRect();
    if (!rect || (rect.width === 0 && rect.height === 0)) return setOpen(false);
    const width = Math.min(POPOVER_WIDTH, window.innerWidth - MARGIN * 2);
    const left = Math.max(MARGIN, Math.min(rect.left, window.innerWidth - width - MARGIN));
    const bottom = Math.max(MARGIN, window.innerHeight - rect.top + GAP);
    setCoords({ left, bottom, width, maxHeight: Math.max(160, rect.top - GAP - MARGIN) });
  }, []);

  useEffect(() => {
    if (!sidebarOpen) setOpen(false);
  }, [sidebarOpen]);

  useLayoutEffect(() => {
    if (!open) return setCoords(null);
    updatePosition();
    window.addEventListener("resize", updatePosition);
    window.addEventListener("scroll", updatePosition, true);
    return () => {
      window.removeEventListener("resize", updatePosition);
      window.removeEventListener("scroll", updatePosition, true);
    };
  }, [open, updatePosition]);

  useEffect(() => {
    if (!open) return;
    const frame = window.requestAnimationFrame(() => itemRefs.current[initialFocusIndex.current]?.focus());
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!triggerRef.current?.contains(target) && !popoverRef.current?.contains(target)) setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      closeMenu(true);
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      window.cancelAnimationFrame(frame);
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open, closeMenu]);

  function handleMenuKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    const items = itemRefs.current.filter((el): el is HTMLButtonElement => Boolean(el));
    if (!items.length) return;
    const i = items.indexOf(document.activeElement as HTMLButtonElement);
    const next =
      event.key === "ArrowDown" ? (i + 1) % items.length :
      event.key === "ArrowUp" ? (i - 1 + items.length) % items.length :
      event.key === "Home" ? 0 :
      event.key === "End" ? items.length - 1 : -1;
    if (next >= 0) {
      event.preventDefault();
      items[next]?.focus();
    } else if (event.key === "Tab") {
      setOpen(false);
    }
  }

  let flatIndex = 0;

  return (
    <>
      <button
        ref={triggerRef}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        aria-label={collapsed ? `${displayName} · ${workspaceName}` : undefined}
        title={collapsed ? `${displayName} · ${workspaceName}` : undefined}
        onClick={() => { initialFocusIndex.current = 0; setOpen((prev) => !prev); }}
        onKeyDown={(e) => {
          if (open || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
          e.preventDefault();
          initialFocusIndex.current = e.key === "ArrowUp" ? 6 : 0;
          setOpen(true);
        }}
        className={`group flex w-full items-center gap-2 rounded-xl py-2 text-left transition-colors ${
          collapsed ? "justify-center px-1.5" : "justify-between px-2.5"
        } ${open ? "bg-[var(--bg-surface)] text-primary" : "hover:bg-[var(--bg-surface)]"}`}
      >
        <span className="flex min-w-0 items-center gap-2.5">
          <Avatar name={displayName} url={avatarUrl} size="h-[26px] w-[26px]" dot={showRuntimeWarningDot} />
          {!collapsed && (
            <span className="min-w-0">
              <span className="block truncate text-[12.5px] font-medium leading-tight text-primary">{displayName}</span>
              <span className="block truncate text-[11px] leading-tight text-muted">{workspaceName}</span>
            </span>
          )}
        </span>
        {!collapsed && (
          <ChevronsUpDown className="h-[13px] w-[13px] shrink-0 text-muted transition-colors group-hover:text-secondary" strokeWidth={1.75} />
        )}
      </button>

      {open && coords && typeof document !== "undefined" && createPortal(
        <div
          ref={popoverRef}
          id={menuId}
          role="menu"
          data-nexus-portal="account-menu"
          aria-label="Account and settings"
          onKeyDown={handleMenuKeyDown}
          style={{ position: "fixed", left: `${coords.left}px`, bottom: `${coords.bottom}px`, width: `${coords.width}px`, maxHeight: `${coords.maxHeight}px` }}
          className="popover-surface z-[100] flex flex-col overflow-y-auto rounded-2xl border border-border-subtle p-1.5 backdrop-blur-xl"
        >
          <div className="flex items-center gap-2.5 px-2.5 py-2">
            <Avatar name={displayName} url={avatarUrl} size="h-7 w-7" />
            <div className="min-w-0">
              <div className="truncate text-[13px] font-medium leading-tight text-primary">{displayName}</div>
              <div className="truncate text-[11px] leading-tight text-muted">{workspaceName}</div>
            </div>
          </div>

          {groups.map((group, groupIndex) => (
            <div key={groupIndex}>
              <div role="separator" className="my-1 h-px bg-border-subtle" />
              <div className="space-y-0.5">
                {group.map((item) => {
                  const Icon = item.icon;
                  const idx = flatIndex++;
                  return (
                    <button
                      key={item.label}
                      ref={(el) => { itemRefs.current[idx] = el; }}
                      type="button"
                      role="menuitem"
                      title={item.title}
                      onClick={() => { setOpen(false); onOpenSettings(item.section); }}
                      className="group flex w-full items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-[12.5px] text-secondary transition-colors hover:bg-surface-elevated hover:text-primary focus-visible:bg-surface-elevated focus-visible:text-primary"
                    >
                      <span className="flex min-w-0 items-center gap-2.5">
                        <Icon className="h-4 w-4 shrink-0 text-muted transition-colors group-hover:text-secondary group-focus-visible:text-secondary" strokeWidth={1.75} />
                        <span className="truncate">{item.label}</span>
                      </span>
                      {item.trailing && <span className="flex shrink-0 items-center gap-1.5">{item.trailing}</span>}
                    </button>
                  );
                })}
              </div>
            </div>
          ))}
        </div>,
        document.body,
      )}
    </>
  );
}
