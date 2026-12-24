import { MessageSquare, MoreHorizontal, OctagonX, Trash2, X } from "lucide-react";
import { useState } from "react";

export function TaskInspectorActions({ disabled, onClose, onContinue, onCancelTask, onDeleteTask }: {
  disabled: boolean;
  onClose: () => void;
  onContinue: () => void;
  onCancelTask: () => void;
  onDeleteTask: () => void;
}) {
  const [open, setOpen] = useState(false);
  const actions = [
    { label: "Continue in Chat", icon: MessageSquare, action: onContinue, danger: false },
    { label: "Cancel task", icon: OctagonX, action: onCancelTask, danger: false },
    { label: "Delete task", icon: Trash2, action: onDeleteTask, danger: true },
  ];

  return (
    <div className="relative flex shrink-0 items-center gap-1" onKeyDown={(event) => {
      if (open && event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        setOpen(false);
      }
    }}>
      <button
        type="button"
        aria-label="Task actions"
        aria-expanded={open}
        disabled={disabled}
        onClick={() => setOpen(!open)}
        className="flex size-8 items-center justify-center rounded-lg text-secondary hover:bg-surface-elevated hover:text-primary disabled:opacity-50"
      >
        <MoreHorizontal className="size-4" strokeWidth={1.75} />
      </button>
      <button
        type="button"
        aria-label="Close task inspector"
        disabled={disabled}
        onClick={onClose}
        className="flex size-8 items-center justify-center rounded-lg text-secondary hover:bg-surface-elevated hover:text-primary disabled:opacity-50"
      >
        <X className="size-4" strokeWidth={1.75} />
      </button>
      {open && (
        <div className="popover-surface absolute right-0 top-full z-10 mt-1 w-48 rounded-xl border border-border-subtle p-1 text-xs">
          {actions.map(({ label, icon: Icon, action, danger }) => (
            <button
              key={label}
              type="button"
              disabled={disabled}
              onClick={() => { setOpen(false); action(); }}
              className={`flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left ${danger ? "text-danger hover:bg-danger-bg" : "text-primary hover:bg-surface-elevated"}`}
            >
              <Icon className="size-3.5" strokeWidth={1.75} />
              {label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
