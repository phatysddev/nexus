import { useState } from "react";
import { Plus, Server, Trash2, Wifi } from "lucide-react";
import { Button, Card, StatusPill } from "../../../components/ui";
import type {
  RemoteRuntimeSummary,
  RemoteRuntimeTestResult,
  SaveRemoteRuntimeInput,
} from "../../../types";

interface RemoteRuntimesCardProps {
  servers: RemoteRuntimeSummary[];
  testResults: Record<string, RemoteRuntimeTestResult>;
  testingId: string | null;
  saving: boolean;
  onSave: (input: SaveRemoteRuntimeInput) => Promise<boolean>;
  onDelete: (id: string) => void;
  onTest: (id: string) => void;
}

function pillForResult(res?: RemoteRuntimeTestResult) {
  if (!res) return { tone: "neutral" as const, label: "Untested" };
  switch (res.status) {
    case "connected":
      return { tone: "mint" as const, label: `Connected · ${res.latencyMs}ms` };
    case "auth_failed":
      return { tone: "danger" as const, label: "Auth failed" };
    case "blocked_by_policy":
      return { tone: "amber" as const, label: "Blocked (Local-only)" };
    default:
      return { tone: "danger" as const, label: "Unreachable" };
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
    <Card variant="form">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2">
          <Server className="h-4 w-4 text-mint" strokeWidth={1.75} />
          <div>
            <h2 className="text-sm font-medium text-primary">
              NEXUS Server (Remote Runtime)
            </h2>
            <p className="text-xs text-secondary">
              Dispatch external runs to headless `nexus serve` workers; tokens stay in `auth.json` (0600).
            </p>
          </div>
        </div>
        <Button variant="secondary" onClick={() => setShowAdd((v) => !v)}>
          <Plus className="h-3.5 w-3.5" strokeWidth={1.75} />
          <span>{showAdd ? "Close" : "Add server"}</span>
        </Button>
      </div>

      {showAdd && (
        <form
          onSubmit={(e) => void handleSubmit(e)}
          className="space-y-3 rounded-xl border border-border-strong bg-canvas p-4"
        >
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <label className="block text-[11px] text-muted">
              Server Name
              <input
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="Home Lab Worker"
                className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs text-primary focus:border-border-strong focus:outline-none"
              />
            </label>
            <label className="block text-[11px] text-muted">
              Worker URL
              <input
                required
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="https://worker.lan:7420"
                className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
              />
            </label>
          </div>

          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <label className="block text-[11px] text-muted">
              Bearer Token (`nxr_*` → saved to auth.json)
              <input
                type="password"
                value={token}
                onChange={(e) => setToken(e.target.value)}
                placeholder="nxr_..."
                className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
              />
            </label>
            <label className="block text-[11px] text-muted">
              Or Env Reference (optional)
              <input
                type="text"
                value={tokenRef}
                onChange={(e) => setTokenRef(e.target.value)}
                placeholder="{env:NEXUS_REMOTE_TOKEN}"
                className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-1.5 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
              />
            </label>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 pt-1 text-xs text-secondary">
            <div className="flex flex-wrap items-center gap-4">
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={tlsVerify}
                  onChange={(e) => setTlsVerify(e.target.checked)}
                />
                <span>Verify TLS certificates</span>
              </label>
              <label className="flex items-center gap-2">
                <input
                  type="checkbox"
                  checked={allowLocalLan}
                  onChange={(e) => setAllowLocalLan(e.target.checked)}
                />
                <span>Allow this private LAN IP in Local-only mode (RFC1918 only)</span>
              </label>
            </div>
            <Button type="submit" variant="primarySmall" disabled={saving}>
              {saving ? "Saving…" : "Save server"}
            </Button>
          </div>
        </form>
      )}

      <div className="divide-y divide-border-subtle rounded-xl border border-border-subtle bg-canvas">
        {servers.length === 0 ? (
          <div className="px-4 py-3 text-xs text-muted">
            No remote NEXUS Server workers configured. Run `nexus serve` on another host to add one.
          </div>
        ) : (
          servers.map((srv) => {
            const res = testResults[srv.id];
            const pill = pillForResult(res);
            return (
              <div key={srv.id} className="space-y-1.5 px-4 py-3 text-xs">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-medium text-primary">{srv.name}</span>
                      <span className="font-mono text-[11px] text-muted">{srv.url}</span>
                      {srv.allowLocalLan && (
                        <StatusPill tone="neutral" label="LAN allowlisted" />
                      )}
                    </div>
                    <div className="mt-0.5 text-[11px] text-muted">
                      Token: {srv.maskedToken ?? srv.authTokenRef ?? "None"} · TLS{" "}
                      {srv.tlsVerify ? "verified" : "self-signed"}
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    <StatusPill tone={pill.tone} label={pill.label} dot />
                    <Button
                      variant="compact"
                      disabled={testingId === srv.id}
                      onClick={() => onTest(srv.id)}
                    >
                      <Wifi className="h-3 w-3" strokeWidth={1.75} />
                      <span>{testingId === srv.id ? "Testing…" : "Test"}</span>
                    </Button>
                    <Button variant="compact" onClick={() => onDelete(srv.id)}>
                      <Trash2 className="h-3 w-3 text-danger" strokeWidth={1.75} />
                    </Button>
                  </div>
                </div>
                {res && (
                  <div
                    className={`text-[11px] ${
                      res.ok ? "text-mint" : "text-amber"
                    }`}
                  >
                    {res.message}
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
