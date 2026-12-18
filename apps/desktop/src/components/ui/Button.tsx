import type { ComponentPropsWithoutRef } from "react";

const variants = {
  dismiss: "shrink-0 rounded px-1.5 py-0.5 hover:bg-danger/20",
  refresh: "inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-50",
  secondary: "inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary",
  primary: "inline-flex items-center gap-1.5 rounded-lg bg-mint px-3.5 py-2 text-[13px] font-semibold text-mint-text transition-opacity hover:opacity-90",
  choiceCard: "flex flex-col justify-between rounded-xl border border-border-subtle bg-surface p-5 text-left transition-colors hover:border-mint/50 hover:bg-surface-elevated",
  draft: "rounded-lg border border-border-strong bg-surface px-3.5 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50",
  primarySmall: "rounded-lg bg-mint px-4 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-40",
  compact: "inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary",
  outlinedAction: "inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50",
};

type ButtonProps = Omit<ComponentPropsWithoutRef<"button">, "className"> & {
  variant: keyof typeof variants;
};

export function Button({ variant, type = "button", ...props }: ButtonProps) {
  return <button type={type} className={variants[variant]} {...props} />;
}
