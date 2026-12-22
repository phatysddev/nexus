import type { ComponentPropsWithoutRef } from "react";

const focus = "focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:cursor-not-allowed disabled:opacity-50";

const variants = {
  ghost: `inline-flex items-center gap-1.5 rounded-lg px-2.5 py-2 text-xs font-medium text-secondary transition-colors hover:bg-surface-elevated hover:text-primary ${focus}`,
  dismiss: `shrink-0 rounded-lg px-1.5 py-0.5 hover:bg-danger/20 ${focus}`,
  refresh: `inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary ${focus}`,
  secondary: `inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary ${focus}`,
  primary: `inline-flex items-center gap-1.5 rounded-lg bg-mint px-3.5 py-2 text-[13px] font-semibold text-mint-text transition-opacity hover:opacity-90 ${focus}`,
  choiceCard: `flex flex-col justify-between rounded-xl border border-border-subtle bg-surface p-5 text-left transition-colors hover:border-mint/50 hover:bg-surface-elevated ${focus}`,
  draft: `rounded-lg border border-border-strong bg-surface px-3.5 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated ${focus}`,
  primarySmall: `rounded-lg bg-mint px-4 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 ${focus}`,
  compact: `inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary ${focus}`,
  outlinedAction: `inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-1.5 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated ${focus}`,
};

type ButtonProps = Omit<ComponentPropsWithoutRef<"button">, "className"> & {
  variant: keyof typeof variants;
};

export function Button({ variant, type = "button", ...props }: ButtonProps) {
  return <button type={type} className={variants[variant]} {...props} />;
}
