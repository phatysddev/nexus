import { RefreshCw, Server } from "lucide-react";
import { Button, Card, StatusPill } from "../../../components/ui";
import type { AdapterDetectionResult } from "../../../types";

interface AdapterHealthCardProps {
  adapterHealth: AdapterDetectionResult[];
  checking: boolean;
  onRecheck: () => void;
}

export function AdapterHealthCard({
  adapterHealth,
  checking,
  onRecheck,
}: AdapterHealthCardProps) {
  return (
    <Card variant="form">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Server className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <h2 className="text-sm font-medium text-primary">
            External Agent Adapter Health
          </h2>
        </div>
        <Button variant="compact" disabled={checking} onClick={onRecheck}>
          <RefreshCw className="h-3 w-3" strokeWidth={1.75} />
          <span>{checking ? "Checking…" : "Re-check"}</span>
        </Button>
      </div>

      <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
        {adapterHealth.length === 0 ? (
          <div className="px-4 py-3 text-xs text-muted">
            No adapter diagnostics loaded yet.
          </div>
        ) : (
          adapterHealth.map((item) => (
            <div
              key={item.adapter}
              className="flex flex-wrap items-center justify-between gap-2 px-4 py-3 text-xs"
            >
              <div>
                <div className="font-mono font-medium text-primary">
                  {item.adapter}
                </div>
                <div className="text-[11px] text-muted">{item.message}</div>
              </div>
              <StatusPill
                tone={item.installed ? "mint" : "amber"}
                label={item.installed ? "Ready" : "Not installed"}
              />
            </div>
          ))
        )}
      </div>
    </Card>
  );
}
