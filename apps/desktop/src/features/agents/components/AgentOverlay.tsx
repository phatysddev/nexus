import type { ReactNode } from "react";
import { DialogOverlay } from "../../../components/ui/SlideOverDrawer";

export function AgentOverlay({ label, onClose, children }: {
  label: string;
  onClose: () => void;
  children: ReactNode;
}) {
  return (
    <DialogOverlay label={label} placement="center" onRequestClose={onClose}>
      {children}
    </DialogOverlay>
  );
}
