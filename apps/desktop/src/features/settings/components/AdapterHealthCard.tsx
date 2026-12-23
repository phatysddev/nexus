import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { Button, StatusDot } from "../../../components/ui";
import { collapseEmbeddedHomePaths, collapseHomePath } from "../../../lib/format";
import type {
  AdapterDetectionResult,
  AdapterPreflightStatus,
  ExternalAdapterKind,
} from "../../../types";
import { SettingsGroup } from "./SettingsPrimitives";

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

function preflightStatus(status: AdapterPreflightStatus): {
  tone: "mint" | "amber" | "danger" | "muted";
  label: string;
} {
  switch (status) {
    case "ready":
      return { tone: "mint", label: "Ready" };
    case "auth_required":
      return { tone: "amber", label: "Auth required" };
    case "missing_binary":
      return { tone: "muted", label: "Not detected" };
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
    <SettingsGroup
      title="External agent adapters"
      className="mt-8"
      action={
        <button
          type="button"
          disabled={checking}
          onClick={onRecheck}
          className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:opacity-45"
        >
          <RefreshCw
            className={`h-3 w-3 ${checking ? "animate-spin" : ""}`}
            strokeWidth={1.75}
          />
          <span>{checking ? "Checking…" : "Re-check"}</span>
        </button>
      }
    >
      {adapterHealth.length === 0 ? (
        <div className="py-3.5 text-xs text-muted">
          No adapter diagnostics loaded yet.
        </div>
      ) : (
        adapterHealth.map((item) => {
          const st = preflightStatus(item.status);
          const isEditing = editing === item.adapter;
          const resolvedPath = item.binaryPath ?? item.executablePath;
          return (
            <div key={item.adapter} className="py-3.5 text-xs">
              <div className="flex flex-wrap items-start justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-mono text-[13px] font-medium text-primary">
                      {item.adapter}
                    </span>
                    <span
                      className={`inline-flex items-center gap-1.5 text-xs ${
                        st.tone === "mint"
                          ? "text-mint"
                          : st.tone === "amber"
                            ? "text-amber"
                            : st.tone === "danger"
                              ? "text-danger"
                              : "text-muted"
                      }`}
                    >
                      <StatusDot tone={st.tone} />
                      <span>{st.label}</span>
                    </span>
                    {item.version && (
                      <span className="font-mono text-[11px] text-muted">
                        {item.version}
                      </span>
                    )}
                    <span className="font-mono text-[11px] tabular-nums text-muted">
                      {item.latencyMs}ms
                    </span>
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[11.5px] text-secondary">
                    {resolvedPath ? collapseHomePath(resolvedPath) : "No binary resolved on PATH"}
                  </div>
                  <div className="mt-0.5 text-[11px] text-muted">
                    {collapseEmbeddedHomePaths(item.authDetail)}
                  </div>
                </div>

                <button
                  type="button"
                  onClick={() => setEditing(isEditing ? null : item.adapter)}
                  className="shrink-0 rounded-md px-2 py-1 text-xs text-muted transition-colors hover:bg-surface-elevated/60 hover:text-primary"
                >
                  {isEditing ? "Close" : "Override"}
                </button>
              </div>

              {item.remediationHint && (
                <p className="mt-1.5 text-[11px] text-amber">
                  {collapseEmbeddedHomePaths(item.remediationHint)}
                </p>
              )}

              {isEditing && (
                <div className="mt-3 grid grid-cols-1 gap-3 border-t border-border-subtle/60 pt-3 pl-3 sm:grid-cols-2">
                  <div>
                    <label className="block text-[11px] text-muted">
                      Custom binary path
                    </label>
                    <input
                      type="text"
                      value={binDraft}
                      onChange={(e) => setBinDraft(e.target.value)}
                      placeholder="/usr/local/bin/codex"
                      className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-2.5 font-mono text-[11.5px] text-primary placeholder:text-muted outline-none focus:border-border-strong"
                    />
                  </div>
                  <div>
                    <label className="block text-[11px] text-muted">
                      Extra CLI flags
                    </label>
                    <div className="mt-1 flex gap-2">
                      <input
                        type="text"
                        value={argsDraft}
                        onChange={(e) => setArgsDraft(e.target.value)}
                        placeholder="--model o3 --quiet"
                        className="h-8 min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface-recessed px-2.5 font-mono text-[11.5px] text-primary placeholder:text-muted outline-none focus:border-border-strong"
                      />
                      <Button
                        variant="secondary"
                        disabled={savingAdapter === item.adapter}
                        onClick={() =>
                          void onSaveAdapter({
                            adapter: item.adapter,
                            executablePath: binDraft,
                            extraArgsText: argsDraft,
                          }).then(() => setEditing(null))
                        }
                      >
                        {savingAdapter === item.adapter ? "Saving…" : "Save"}
                      </Button>
                    </div>
                  </div>
                </div>
              )}
            </div>
          );
        })
      )}
    </SettingsGroup>
  );
}
