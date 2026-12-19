import type { ReactNode } from "react";

interface TabsProps<T extends string> {
  items: readonly T[];
  value: T;
  onChange: (item: T) => void;
  children: (item: T) => ReactNode;
  variant?: "text" | "count" | "status";
}

const layout = {
  text: "",
  count: "inline-flex items-center gap-1.5 ",
  status: "inline-flex items-center gap-2 ",
};

export function Tabs<T extends string>({
  items, value, onChange, children, variant = "text",
}: TabsProps<T>) {
  return (
    <div className="flex items-center gap-1">
      {items.map((item) => (
        <button
          key={item}
          type="button"
          onClick={() => onChange(item)}
          className={`${layout[variant]}rounded-lg px-3 py-1.5 text-[13px] font-medium transition-colors focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:cursor-not-allowed disabled:opacity-50 ${
            value === item
              ? "bg-mint-bg text-primary"
              : "text-secondary hover:bg-surface-elevated hover:text-primary"
          }`}
        >
          {children(item)}
        </button>
      ))}
    </div>
  );
}
