import { useState } from "react";
import { AlertTriangle, ChevronRight, ShieldCheck } from "lucide-react";
import { StatusDot } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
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

  const [scopesOpen, setScopesOpen] = useState(false);

  const isReauth = googleAuth.reauthRequired;
  const isConnected = googleAuth.connected;
  const tone = isReauth ? "amber" : isConnected ? "mint" : "muted";
  const statusText = isReauth
    ? "Re-authentication required"
    : isConnected
      ? googleAuth.accountEmail
        ? `Connected · ${googleAuth.accountEmail}`
        : "Connected"
      : "Not connected";

  return (
    <section className="border-t border-border-subtle py-3.5">
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex min-w-0 flex-1 items-center gap-2.5">
          {isReauth ? (
            <AlertTriangle className="h-4 w-4 shrink-0 text-amber" strokeWidth={1.75} />
          ) : (
            <ShieldCheck className="h-4 w-4 shrink-0 text-muted" strokeWidth={1.75} />
          )}
          <div className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-0.5">
            <span className="truncate text-[13.5px] font-medium text-primary">
              Google Workspace OAuth
            </span>
            <span
              className={`inline-flex shrink-0 items-center gap-1.5 text-xs ${
                isReauth
                  ? "text-amber"
                  : isConnected
                    ? "text-mint"
                    : "text-muted"
              }`}
            >
              <StatusDot tone={tone} />
              <span className="truncate">{statusText}</span>
            </span>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-2 text-xs">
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
              className="rounded-md px-2 py-1 font-medium text-amber transition-colors hover:bg-amber-bg disabled:opacity-45"
            >
              {oauthPending ? "Waiting…" : "Re-auth"}
            </button>
          )}
          <button
            type="button"
            onClick={() => {
              setOauthMessage(null);
              setGoogleModalOpen(true);
            }}
            className={`rounded-md px-2 py-1 transition-colors hover:bg-surface-elevated/60 ${
              isConnected || isReauth
                ? "text-secondary hover:text-primary"
                : "font-medium text-mint hover:text-primary"
            }`}
          >
            {isConnected || isReauth ? "Manage" : "Connect"}
          </button>
          {(isConnected || isReauth) && (
            <button
              type="button"
              disabled={oauthPending}
              onClick={() => void handleDisconnectGoogleOAuth()}
              className="rounded-md px-2 py-1 text-muted transition-colors hover:bg-surface-elevated/60 hover:text-danger disabled:opacity-45"
            >
              Disconnect
            </button>
          )}
        </div>
      </div>

      {googleAuth.grantedScopes.length > 0 && (
        <div className="mt-2 pl-6">
          <button
            type="button"
            aria-expanded={scopesOpen}
            onClick={() => setScopesOpen((open) => !open)}
            className="inline-flex items-center gap-1 text-xs text-muted transition-colors hover:text-secondary"
          >
            <span>Scopes ({googleAuth.grantedScopes.length})</span>
            <ChevronRight
              className={`h-3.5 w-3.5 transition-transform ${scopesOpen ? "rotate-90" : ""}`}
              strokeWidth={1.75}
            />
          </button>
          {scopesOpen && (
            <p className="mt-1.5 font-mono text-[11px] leading-relaxed text-secondary">
              {googleAuth.grantedScopes.map(shortScopeLabel).join(" · ")}
            </p>
          )}
        </div>
      )}

      {oauthMessage && (
        <p
          role="status"
          className={`mt-2 pl-6 font-mono text-[11px] ${
            oauthMessage.startsWith("Error") ? "text-danger" : "text-mint"
          }`}
        >
          {collapseEmbeddedHomePaths(oauthMessage)}
        </p>
      )}
    </section>
  );
}
