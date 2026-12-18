import { Activity, Copy, RefreshCw } from "lucide-react";
import { Button, Card, StatusPill } from "../../../components/ui";
import type { RuntimeStatus } from "../../../types";

function formatUptime(secs: number): string {
  const hrs = Math.floor(secs / 3600);
  const mins = Math.floor((secs % 3600) / 60);
  const rem = secs % 60;
  return hrs > 0 ? `${hrs}h ${mins}m` : mins > 0 ? `${mins}m ${rem}s` : `${rem}s`;
}

interface RuntimeBridgeCardProps {
  status: RuntimeStatus | null;
  restarting: boolean;
  copiedToken: boolean;
  onRestartBridge: () => void;
  onCopyToken: () => void;
}

export function RuntimeBridgeCard({
  status,
  restarting,
  copiedToken,
  onRestartBridge,
  onCopyToken,
}: RuntimeBridgeCardProps) {
  return (
    <Card variant="form">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Activity className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">
              Local Rust Runtime &amp; Axum Bridge
            </h2>
            <p className="text-xs text-secondary">
              Bound strictly to 127.0.0.1 with a per-session bearer token.
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <StatusPill
            tone={status?.running ? "mint" : "neutral"}
            label={status?.running ? "Running" : "Starting"}
          />
          <Button
            variant="secondary"
            disabled={restarting}
            onClick={onRestartBridge}
          >
            <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>{restarting ? "Restarting…" : "Restart bridge"}</span>
          </Button>
        </div>
      </div>

      <dl className="grid grid-cols-1 gap-3 rounded-xl border border-border-subtle bg-canvas p-4 text-xs sm:grid-cols-3">
        <div>
          <dt className="text-muted">Uptime / Active Tasks</dt>
          <dd className="mt-1 font-mono text-primary">
            {formatUptime(status?.uptimeSecs ?? 0)} · {status?.activeTasks ?? 0}{" "}
            running
          </dd>
        </div>
        <div>
          <dt className="text-muted">Local Bridge Address</dt>
          <dd className="mt-1 font-mono text-mint">
            {status?.bridgeAddr ? `http://${status.bridgeAddr}` : "Disabled"}
          </dd>
        </div>
        <div>
          <dt className="text-muted">Session Bearer Token</dt>
          <dd className="mt-1 flex items-center gap-2">
            <span className="font-mono text-secondary">
              {status?.maskedBridgeToken ?? "—"}
            </span>
            {status?.bridgeToken && (
              <Button variant="compact" onClick={onCopyToken}>
                <Copy className="h-3 w-3" strokeWidth={1.75} />
                <span>{copiedToken ? "Copied" : "Copy"}</span>
              </Button>
            )}
          </dd>
        </div>
      </dl>
    </Card>
  );
}
