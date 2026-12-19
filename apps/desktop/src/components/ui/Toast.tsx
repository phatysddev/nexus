import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";

export type ToastTone = "success" | "error" | "info";

export interface ToastItem {
  id: number;
  tone: ToastTone;
  message: string;
}

const toneStyles: Record<ToastTone, { container: string; icon: typeof Info }> = {
  success: {
    container: "border-mint/40 bg-surface-elevated text-primary",
    icon: CheckCircle2,
  },
  error: {
    container: "border-danger/40 bg-surface-elevated text-danger",
    icon: AlertCircle,
  },
  info: {
    container: "border-border-strong bg-surface-elevated text-primary",
    icon: Info,
  },
};

interface ToastStackProps {
  items: ToastItem[];
  onDismiss: (id: number) => void;
}

export function ToastStack({ items, onDismiss }: ToastStackProps) {
  if (items.length === 0) return null;

  return (
    <div
      aria-live="polite"
      aria-relevant="additions"
      className="pointer-events-none fixed right-5 bottom-5 z-[60] flex w-full max-w-sm flex-col gap-2"
    >
      {items.map((item) => {
        const style = toneStyles[item.tone];
        const Icon = style.icon;
        const iconColor =
          item.tone === "success"
            ? "text-mint"
            : item.tone === "error"
              ? "text-danger"
              : "text-secondary";

        return (
          <div
            key={item.id}
            role="status"
            className={`pointer-events-auto flex items-start gap-2.5 rounded-xl border px-3.5 py-2.5 text-[13px] shadow-lg ${style.container}`}
          >
            <Icon className={`mt-0.5 h-4 w-4 shrink-0 ${iconColor}`} strokeWidth={1.75} />
            <span className="min-w-0 flex-1 break-words leading-snug text-primary">
              {item.message}
            </span>
            <button
              type="button"
              onClick={() => onDismiss(item.id)}
              aria-label="Dismiss notification"
              className="shrink-0 rounded-lg p-0.5 text-muted transition-colors hover:bg-surface hover:text-primary focus-visible:outline-2 focus-visible:outline-mint"
            >
              <X className="h-3.5 w-3.5" strokeWidth={1.75} />
            </button>
          </div>
        );
      })}
    </div>
  );
}
