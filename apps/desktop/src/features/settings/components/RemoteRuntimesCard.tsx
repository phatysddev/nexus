import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import { Button, Checkbox, StatusDot } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import type {
  RemoteRuntimeSummary,
  RemoteRuntimeTestResult,
  SaveRemoteRuntimeInput,
} from "../../../types";
import { SettingsGroup } from "./SettingsPrimitives";

interface RemoteRuntimesCardProps {
  servers: RemoteRuntimeSummary[];
  testResults: Record<string, RemoteRuntimeTestResult>;
  testingId: string | null;
  saving: boolean;
  onSave: (input: SaveRemoteRuntimeInput) => Promise<boolean>;
  onDelete: (id: string) => void;
  onTest: (id: string) => void;
}

function statusForResult(res?: RemoteRuntimeTestResult): {
  tone: "mint" | "amber" | "danger" | "muted";
  label: string;
} {
  if (!res) return { tone: "muted", label: "Untested" };
  switch (res.status) {
    case "connected":
      return { tone: "mint", label: `Connected · ${res.latencyMs}ms` };
    case "auth_failed":
      return { tone: "danger", label: "Auth failed" };
    case "blocked_by_policy":
      return { tone: "amber", label: "Blocked" };
    default:
      return { tone: "danger", label: "Unreachable" };
  }
}

export function RemoteRuntimesCard({
  servers,
  testResults,
  testingId,
  saving,
  onSave,
  onDelete,
  onTest,
}: RemoteRuntimesCardProps) {
  const [showAdd, setShowAdd] = useState(false);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("http://127.0.0.1:7420");
  const [token, setToken] = useState("");
  const [tokenRef, setTokenRef] = useState("");
  const [tlsVerify, setTlsVerify] = useState(true);
  const [allowLocalLan, setAllowLocalLan] = useState(false);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    const ok = await onSave({
      name: name.trim(),
      url: url.trim(),
      authToken: token.trim() || null,
      authTokenRef: tokenRef.trim() || null,
      tlsVerify,
      allowLocalLan,
    });
    if (ok) {
      setName("");
      setUrl("http://127.0.0.1:7420");
      setToken("");
      setTokenRef("");
      setAllowLocalLan(false);
      setShowAdd(false);
    }
  }

  return (
    <SettingsGroup
      title="Remote runtimes"
      description="Dispatch external runs to headless nexus serve workers."
      className="mt-8"
      action={
        <button
          type="button"
          onClick={() => setShowAdd((v) => !v)}
          className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
        >
          <Plus className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>{showAdd ? "Close" : "Add server"}</span>
        </button>
      }
    >
      {showAdd && (
        <form onSubmit={(e) => void handleSubmit(e)} className="space-y-3 py-4">
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <label className="block text-xs text-secondary">
              Server name
              <input
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Home Lab Worker"
                className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-2.5 text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
              />
            </label>
            <label className="block text-xs text-secondary">
              Worker URL
              <input
                required
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="https://worker.lan:7420"
                className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-2.5 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
              />
            </label>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <label className="block text-xs text-secondary">
              Bearer token (saved to auth.json)
              <input
                type="password"
                value={token}
                onChange={(e) => setToken(e.target.value)}
                placeholder="nxr_..."
                className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-2.5 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
              />
            </label>
            <label className="block text-xs text-secondary">
              Env reference (optional)
              <input
                type="text"
                value={tokenRef}
                onChange={(e) => setTokenRef(e.target.value)}
                placeholder="{env:NEXUS_REMOTE_TOKEN}"
                className="mt-1 h-8 w-full rounded-lg border border-border-subtle bg-surface-recessed px-2.5 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
              />
            </label>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 pt-1 text-xs text-secondary">
            <div className="flex flex-wrap items-center gap-4">
              <Checkbox
                checked={tlsVerify}
                onChange={setTlsVerify}
                label="Verify TLS certificates"
              />
              <Checkbox
                checked={allowLocalLan}
                onChange={setAllowLocalLan}
                label="Allow private LAN IP in Local-only mode"
              />
            </div>
            <Button type="submit" variant="primarySmall" disabled={saving}>
              {saving ? "Saving…" : "Save server"}
            </Button>
          </div>
        </form>
      )}

      {servers.length === 0 ? (
        <div className="py-3.5 text-xs text-muted">
          No remote workers configured. Run <code className="font-mono">nexus serve</code> on another host to add one.
        </div>
      ) : (
        servers.map((srv) => {
          const res = testResults[srv.id];
          const st = statusForResult(res);
          return (
            <div key={srv.id} className="py-3.5 text-xs">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div className="min-w-0 flex-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-[13.5px] font-medium text-primary">
                      {srv.name}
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
                    {srv.allowLocalLan && (
                      <span className="text-[11px] text-muted">LAN allowlisted</span>
                    )}
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[11.5px] text-muted">
                    {srv.url} · Token: {srv.maskedToken ?? srv.authTokenRef ?? "None"} · TLS{" "}
                    {srv.tlsVerify ? "verified" : "self-signed"}
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-2">
                  <button
                    type="button"
                    disabled={testingId === srv.id}
                    onClick={() => onTest(srv.id)}
                    className="rounded-md px-2 py-1 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:opacity-45"
                  >
                    {testingId === srv.id ? "Testing…" : "Test"}
                  </button>
                  <button
                    type="button"
                    aria-label={`Remove ${srv.name}`}
                    onClick={() => onDelete(srv.id)}
                    className="rounded-md p-1.5 text-muted transition-colors hover:bg-danger-bg hover:text-danger"
                  >
                    <Trash2 className="h-3.5 w-3.5" strokeWidth={1.75} />
                  </button>
                </div>
              </div>
              {res && (
                <p
                  className={`mt-1 text-[11px] ${
                    res.ok ? "text-mint" : "text-amber"
                  }`}
                >
                  {collapseEmbeddedHomePaths(res.message)}
                </p>
              )}
            </div>
          );
        })
      )}
    </SettingsGroup>
  );
}
