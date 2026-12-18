import type { ReactNode } from "react";
import { MasterDetailLayout } from "./MasterDetailLayout";

interface WizardLayoutProps {
  children: ReactNode;
  preview: ReactNode;
}

export function WizardLayout({ children, preview }: WizardLayoutProps) {
  return (
    <MasterDetailLayout>
      <div className="flex-1 overflow-y-auto px-6 py-6">
        <div className="mx-auto max-w-2xl space-y-5">{children}</div>
      </div>
      {preview}
    </MasterDetailLayout>
  );
}
