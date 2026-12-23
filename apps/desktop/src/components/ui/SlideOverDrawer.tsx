import { useLayoutEffect, useRef, type ReactNode, type RefObject } from "react";
import "./slideOverDrawer.css";

interface DialogOverlayProps {
  label: string;
  placement: "end" | "center";
  onRequestClose: () => void;
  initialFocus?: RefObject<HTMLElement | null>;
  blurBackdrop?: boolean;
  children: ReactNode;
}

export function DialogOverlay({
  label, placement, onRequestClose, initialFocus, blurBackdrop, children,
}: DialogOverlayProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  const pointerStartedOutside = useRef(false);

  useLayoutEffect(() => {
    const element = dialog.current;
    if (!element) return;
    const trigger = document.activeElement;
    element.showModal();
    initialFocus?.current?.focus({ preventScroll: true });
    return () => {
      element.close();
      if (trigger instanceof HTMLElement && trigger.isConnected) {
        trigger.focus({ preventScroll: true });
      }
    };
  }, [initialFocus]);

  return (
    <dialog
      ref={dialog}
      aria-label={label}
      className={`workspace-dialog ${placement === "end" ? "justify-end" : "items-center justify-center p-4"} ${blurBackdrop ? "workspace-dialog--blurred" : ""}`}
      onPointerDown={(event) => {
        pointerStartedOutside.current = event.target === event.currentTarget;
      }}
      onPointerCancel={() => { pointerStartedOutside.current = false; }}
      onClick={(event) => {
        const clickedBackdrop = pointerStartedOutside.current && event.target === event.currentTarget;
        pointerStartedOutside.current = false;
        if (clickedBackdrop) onRequestClose();
      }}
      onCancel={(event) => {
        event.preventDefault();
        onRequestClose();
      }}
    >
      {children}
    </dialog>
  );
}

interface SlideOverDrawerProps {
  label: string;
  panelId?: string;
  panelLabel?: string;
  width: number;
  animated?: boolean;
  highlighted?: boolean;
  /** The feature decides whether to unmount the drawer or keep it open for confirmation. */
  onRequestClose: () => void;
  children: ReactNode;
}

export function SlideOverDrawer({
  label, panelId, panelLabel = label, width, animated, highlighted, onRequestClose, children,
}: SlideOverDrawerProps) {
  return (
    <DialogOverlay label={label} placement="end" onRequestClose={onRequestClose}>
      <aside
        id={panelId}
        aria-label={panelLabel}
        style={{ width }}
        className={`workspace-drawer flex h-full min-h-0 min-w-0 max-w-[92vw] flex-col border-l border-border-subtle ${highlighted ? "workspace-drawer--highlighted" : ""} ${animated ? "workspace-drawer--animated" : ""}`}
      >
        {children}
      </aside>
    </DialogOverlay>
  );
}
