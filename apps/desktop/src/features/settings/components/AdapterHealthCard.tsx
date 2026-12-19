import { useEffect, useState } from "react";
import { RefreshCw, Save, Server, SlidersHorizontal } from "lucide-react";
import { Button, Card, StatusPill } from "../../../components/ui";
import type {
  AdapterDetectionResult,
  AdapterPreflightStatus,
  ExternalAdapterKind,
} from "../../../types";

interface AdapterHealthCardProps {
  adapterHealth: AdapterDetectionResult[];
  checking: boolean;
  savingAdapter: ExternalAdapterKind | null;
  onRecheck: () => void;
  onSaveAdapter: (params: {
    adapter: ExternalAdapterKind;
    executablePath: string;
    extraArgsText: string;
  }) => Promise<void>;
}

function preflightBadge(status: AdapterPreflightStatus): {
  tone: "mint" | "amber" | "danger" | "neutral";
  label: string;
} {
  switch (status) {
    case "ready":
      return { tone: "mint", label: "Ready" };
    case "auth_required":
      return { tone: "amber", label: "Auth required" };
    case "missing_binary":
      return { tone: "neutral", label: "Not detected" };
    case "version_unsupported":
      return { tone: "amber", label: "Version issue" };
    default:
      return { tone: "danger", label: "Error" };
  }
}

export function AdapterHealthCard({
  adapterHealth,
  checking,
  savingAdapter,
  onRecheck,
  onSaveAdapter,
}: AdapterHealthCardProps) {
  const [editing, setEditing] = useState<ExternalAdapterKind | null>(null);
  const [binDraft, setBinDraft] = useState("");
  const [argsDraft, setArgsDraft] = useState("");

  useEffect(() => {
    if (!editing) return;
    const match = adapterHealth.find((a) => a.adapter === editing);
    if (match) {
      setBinDraft(match.binaryPath ?? match.executablePath ?? "");
      setArgsDraft(match.extraArgs.join(" "));
    }
  }, [editing, adapterHealth]);

  return (
    <Card variant="form">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <Server className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <h2 className="text-sm font-medium text-primary">
            External Agent Adapter Pre-flight Diagnostics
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
          adapterHealth.map((item) => {
            const badge = preflightBadge(item.status);
            const isEditing = editing === item.adapter;
            const resolvedPath = item.binaryPath ?? item.executablePath;
            return (
              <div key={item.adapter} className="space-y-2 px-4 py-3 text-xs">
                <div className="flex flex-wrap items-start justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-mono font-medium text-primary">
                        {item.adapter}
                      </span>
                      {item.version && (
                        <span className="rounded bg-surface px-1.5 py-0.5 font-mono text-[10px] text-secondary">
                          {item.version}
                        </span>
                      )}
                      <span className="font-mono text-[10px] text-muted">
                        {item.latencyMs} ms
                      </span>
                    </div>
                    <div className="mt-1 truncate font-mono text-[11px] text-secondary">
                      {resolvedPath ?? "No binary resolved on PATH"}
                    </div>
                    <div className="mt-0.5 text-[11px] text-muted">
                      {item.authDetail}
                    </div>
                  </div>

                  <div className="flex items-center gap-2">
                    <StatusPill tone={badge.tone} label={badge.label} />
                    <Button
                      variant="compact"
                      onClick={() =>
                        setEditing(isEditing ? null : item.adapter)
                      }
                    >
                      <SlidersHorizontal className="h-3 w-3" strokeWidth={1.75} />
                      <span>{isEditing ? "Close" : "Override"}</span>
                    </Button>
                  </div>
                </div>

                {item.remediationHint && (
                  <div className="rounded-lg border border-amber/25 bg-amber-bg/40 px-2.5 py-1.5 text-[11px] text-amber">
                    {item.remediationHint}
                  </div>
                )}

                {isEditing && (
                  <div className="grid grid-cols-1 gap-2 rounded-lg border border-border-subtle bg-surface p-3 sm:grid-cols-2">
                    <div>
                      <label className="block text-[11px] font-semibold uppercase tracking-wider text-muted">
                        Custom binary path
                      </label>
                      <input
                        type="text"
                        value={binDraft}
                        onChange={(e) => setBinDraft(e.target.value)}
                        placeholder="/usr/local/bin/codex"
                        className="mt-1 w-full rounded-lg border border-border-subtle bg-canvas px-2.5 py-1.5 font-mono text-[11px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                      />
                    </div>
                    <div>
                      <label className="block text-[11px] font-semibold uppercase tracking-wider text-muted">
                        Extra CLI flags
                      </label>
                      <div className="mt-1 flex gap-2">
                        <input
                          type="text"
                          value={argsDraft}
                          onChange={(e) => setArgsDraft(e.target.value)}
                          placeholder="--model o3 --quiet"
                          className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1.5 font-mono text-[11px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
                        />
                        <Button
                          variant="compact"
                          disabled={savingAdapter === item.adapter}
                          onClick={() =>
                            void onSaveAdapter({
                              adapter: item.adapter,
                              executablePath: binDraft,
                              extraArgsText: argsDraft,
                            }).then(() => setEditing(null))
                          }
                        >
                          <Save className="h-3 w-3" strokeWidth={1.75} />
                          <span>
                            {savingAdapter === item.adapter
                              ? "Saving…"
                              : "Save"}
                          </span>
                        </Button>
                      </div>
                    </div>
                  </div>
                )}
              </div>
            );
          })
        )}
      </div>
    </Card>
  );
}
