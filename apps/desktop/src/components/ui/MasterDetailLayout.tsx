import type { ReactNode } from "react";

export function MasterDetailLayout({ children }: { children: ReactNode }) {
  return <div className="flex min-h-0 flex-1 overflow-hidden">{children}</div>;
}
