import { Copy, RefreshCw } from "lucide-react";
import { StatusDot } from "../../../components/ui";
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
  const running = Boolean(status?.running);

  return (
    <section>
      <div className="mb-2 text-xs font-medium text-muted">
        Local runtime &amp; bridge
      </div>
      <div className="divide-y divide-border-subtle border-t border-border-subtle">
        <div className="flex flex-wrap items-center justify-between gap-4 py-3.5">
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <span className="text-[13.5px] font-medium text-primary">
                Local Rust Runtime
              </span>
              <span
                className={`inline-flex items-center gap-1.5 text-xs ${
                  running ? "text-mint" : "text-muted"
                }`}
              >
                <StatusDot tone={running ? "mint" : "muted"} />
                <span>{running ? "Running" : "Stopped"}</span>
              </span>
            </div>
            <p className="mt-0.5 text-xs text-muted">
              Bound strictly to 127.0.0.1 with a per-session bearer token.
            </p>
          </div>

          <button
            type="button"
            disabled={restarting}
            onClick={onRestartBridge}
            className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-border-subtle px-2.5 py-1.5 text-xs text-secondary transition-colors hover:border-border-strong hover:text-primary disabled:opacity-45"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 ${restarting ? "animate-spin" : ""}`}
              strokeWidth={1.75}
            />
            <span>{restarting ? "Restarting…" : "Restart"}</span>
          </button>
        </div>

        <dl className="grid grid-cols-1 gap-4 py-3.5 text-xs sm:grid-cols-3">
          <div>
            <dt className="text-muted">Uptime &amp; active tasks</dt>
            <dd className="mt-1 font-mono tabular-nums text-primary">
              {formatUptime(status?.uptimeSecs ?? 0)} · {status?.activeTasks ?? 0}{" "}
              running
            </dd>
          </div>
          <div>
            <dt className="text-muted">Local address</dt>
            <dd
              className={`mt-1 truncate font-mono tabular-nums ${
                status?.bridgeAddr ? "text-mint" : "text-secondary"
              }`}
            >
              {status?.bridgeAddr ? `http://${status.bridgeAddr}` : "Disabled"}
            </dd>
          </div>
          <div>
            <dt className="text-muted">Session token</dt>
            <dd className="mt-1 flex items-center gap-2">
              <span className="truncate font-mono text-secondary">
                {status?.maskedBridgeToken ?? "—"}
              </span>
              {status?.bridgeToken && (
                <button
                  type="button"
                  onClick={onCopyToken}
                  className="inline-flex shrink-0 items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary"
                >
                  <Copy className="h-3 w-3" strokeWidth={1.75} />
                  <span>{copiedToken ? "Copied" : "Copy"}</span>
                </button>
              )}
            </dd>
          </div>
        </dl>
      </div>
    </section>
  );
}
