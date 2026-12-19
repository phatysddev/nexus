import { AlertTriangle, KeyRound, LogOut, ShieldCheck } from "lucide-react";
import { StatusPill } from "../../../components/ui";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";

function shortScopeLabel(scope: string): string {
  const parts = scope.split("/");
  return parts[parts.length - 1] || scope;
}

export function GoogleWorkspaceCard({ model }: { model: PluginsConnectionsModel }) {
  const {
    googleAuth,
    oauthPending,
    oauthMessage,
    setGoogleModalOpen,
    setOauthMessage,
    handleStartGoogleOAuth,
    handleDisconnectGoogleOAuth,
  } = model;

  const isReauth = googleAuth.reauthRequired;
  const isConnected = googleAuth.connected;

  return (
    <section className="rounded-xl border border-border-subtle bg-surface p-4">
      <div className="flex flex-wrap items-start justify-between gap-4">
        <div className="flex min-w-0 flex-1 items-start gap-3">
          <div
            className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border ${
              isReauth
                ? "border-amber/40 bg-amber-bg text-amber"
                : "border-border-subtle bg-canvas text-mint"
            }`}
          >
            {isReauth ? (
              <AlertTriangle className="h-4 w-4" strokeWidth={1.75} />
            ) : (
              <ShieldCheck className="h-4 w-4" strokeWidth={1.75} />
            )}
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-sm font-medium text-primary">
                Google Workspace OAuth 2.0 (PKCE)
              </span>
              {isReauth ? (
                <StatusPill tone="amber" dot label="Re-authentication required" />
              ) : isConnected ? (
                <StatusPill
                  tone="mint"
                  dot
                  label={
                    googleAuth.accountEmail
                      ? `Connected · ${googleAuth.accountEmail}`
                      : "Connected"
                  }
                />
              ) : (
                <StatusPill tone="neutral" label="Not connected" />
              )}
            </div>
            <p className="mt-1 text-[13px] text-secondary">
              {isReauth
                ? "Your Google refresh token expired or was revoked. Re-authenticate to resume live Gmail, Sheets, Drive, and Calendar access."
                : "Shared zero-sidecar OAuth PKCE loopback session stored locally in ~/.config/nexus/auth.json (0600 permissions)."}
            </p>

            {googleAuth.grantedScopes.length > 0 && (
              <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                <span className="text-[11px] font-medium text-muted">
                  Active scopes:
                </span>
                {googleAuth.grantedScopes.map((scope) => (
                  <span
                    key={scope}
                    className="rounded-full border border-border-subtle bg-canvas px-2 py-0.5 font-mono text-[10px] text-secondary"
                  >
                    {shortScopeLabel(scope)}
                  </span>
                ))}
              </div>
            )}
          </div>
        </div>

        <div className="flex shrink-0 flex-wrap items-center gap-2">
          {isReauth && (
            <button
              type="button"
              disabled={oauthPending}
              onClick={() => {
                if (googleAuth.clientId) {
                  void handleStartGoogleOAuth(googleAuth.clientId, "");
                } else {
                  setOauthMessage(null);
                  setGoogleModalOpen(true);
                }
              }}
              className="inline-flex items-center gap-1.5 rounded-lg bg-amber px-3 py-1.5 text-xs font-semibold text-amber-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <KeyRound className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>{oauthPending ? "Waiting…" : "Re-authenticate"}</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => {
              setOauthMessage(null);
              setGoogleModalOpen(true);
            }}
            className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-semibold transition-opacity ${
              isConnected || isReauth
                ? "border border-border-strong bg-surface-elevated text-primary hover:border-mint/40 hover:text-mint"
                : "bg-mint text-mint-text hover:opacity-90"
            }`}
          >
            <KeyRound className="h-3.5 w-3.5" strokeWidth={1.75} />
            <span>
              {isConnected ? "Manage Google OAuth" : "Connect Google Account"}
            </span>
          </button>

          {(isConnected || isReauth) && (
            <button
              type="button"
              disabled={oauthPending}
              onClick={() => void handleDisconnectGoogleOAuth()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-canvas px-2.5 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-danger/40 hover:bg-danger-bg hover:text-danger disabled:opacity-50"
            >
              <LogOut className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Disconnect</span>
            </button>
          )}
        </div>
      </div>

      {oauthMessage && (
        <div
          className={`mt-3 rounded-lg border px-3 py-2 font-mono text-[11px] ${
            oauthMessage.startsWith("Error")
              ? "border-danger/30 bg-danger-bg text-danger"
              : "border-mint/30 bg-mint-bg text-mint"
          }`}
        >
          {oauthMessage}
        </div>
      )}
    </section>
  );
}
