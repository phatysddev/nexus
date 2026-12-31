import { useState } from "react";
import { ChevronRight } from "lucide-react";
import { StatusDot } from "../../../components/ui";
import { collapseEmbeddedHomePaths } from "../../../lib/format";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";

function shortScopeLabel(scope: string): string {
  const parts = scope.split("/");
  return parts[parts.length - 1] || scope;
}

export function GoogleWorkspaceStatusBar({
  model,
}: {
  model: PluginsConnectionsModel;
}) {
  const {
    googleAuth,
    oauthPending,
    oauthMessage,
    setGoogleModalOpen,
    setOauthMessage,
    handleConnectGoogle,
    handleDisconnectGoogleOAuth,
  } = model;

  const [scopesOpen, setScopesOpen] = useState(false);

  const isReauth = googleAuth.reauthRequired;
  const isConnected = googleAuth.connected;
  const showInlineMessage =
    Boolean(oauthMessage) && (oauthPending || oauthMessage!.startsWith("Error"));

  return (
    <div className="mb-2.5 border-b border-border-subtle/70 pb-2">
      <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5">
        <h2 className="text-xs font-medium text-muted">Google Workspace</h2>

        <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs">
          <span
            className={`inline-flex items-center gap-1.5 ${
              isReauth
                ? "text-amber"
                : isConnected
                  ? "text-mint"
                  : "text-muted"
            }`}
          >
            {isReauth ? (
              <StatusDot tone="amber" />
            ) : isConnected ? (
              <StatusDot tone="mint" />
            ) : (
              <span
                aria-hidden="true"
                className="size-1.5 rounded-full border border-muted"
              />
            )}
            <span>
              {isReauth
                ? "Re-auth required"
                : isConnected
                  ? googleAuth.accountEmail
                    ? `Connected · ${googleAuth.accountEmail}`
                    : "Connected"
                  : "Not connected"}
            </span>
          </span>

          {googleAuth.grantedScopes.length > 0 && (
            <>
              <span aria-hidden="true" className="text-border-strong">
                ·
              </span>
              <button
                type="button"
                aria-expanded={scopesOpen}
                onClick={() => setScopesOpen((open) => !open)}
                className="inline-flex items-center gap-0.5 rounded text-muted transition-colors hover:text-secondary focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2"
              >
                <span>Scopes ({googleAuth.grantedScopes.length})</span>
                <ChevronRight
                  className={`h-3 w-3 transition-transform ${scopesOpen ? "rotate-90" : ""}`}
                  strokeWidth={1.75}
                />
              </button>
            </>
          )}

          <span aria-hidden="true" className="text-border-strong">
            ·
          </span>

          {isReauth && (
            <>
              <button
                type="button"
                disabled={oauthPending}
                onClick={() => void handleConnectGoogle()}
                className="rounded font-medium text-amber transition-opacity hover:opacity-80 focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:opacity-45"
              >
                {oauthPending ? "Waiting…" : "Re-auth"}
              </button>
              <span aria-hidden="true" className="text-border-strong">
                ·
              </span>
            </>
          )}

          <button
            type="button"
            disabled={!isConnected && !isReauth && oauthPending}
            onClick={() => {
              if (!isConnected && !isReauth) {
                void handleConnectGoogle();
              } else {
                setOauthMessage(null);
                setGoogleModalOpen(true);
              }
            }}
            className={`rounded transition-colors focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:opacity-45 ${
              isConnected || isReauth
                ? "text-secondary hover:text-primary"
                : "font-medium text-mint hover:text-primary"
            }`}
          >
            {isConnected || isReauth
              ? "Manage"
              : oauthPending
                ? "Connecting…"
                : "Connect"}
          </button>

          {(isConnected || isReauth) && (
            <>
              <span aria-hidden="true" className="text-border-strong">
                ·
              </span>
              <button
                type="button"
                disabled={oauthPending}
                onClick={() => void handleDisconnectGoogleOAuth()}
                className="rounded text-muted transition-colors hover:text-danger focus-visible:outline-2 focus-visible:outline-mint focus-visible:outline-offset-2 disabled:opacity-45"
              >
                Disconnect
              </button>
            </>
          )}
        </div>
      </div>

      {scopesOpen && googleAuth.grantedScopes.length > 0 && (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {googleAuth.grantedScopes.map((scope) => (
            <span
              key={scope}
              title={scope}
              className="rounded-full border border-border-subtle bg-surface px-2 py-0.5 font-mono text-[10.5px] text-secondary"
            >
              {shortScopeLabel(scope)}
            </span>
          ))}
        </div>
      )}

      {showInlineMessage && (
        <p
          role="status"
          className={`mt-1.5 font-mono text-[11px] ${
            oauthMessage!.startsWith("Error") ? "text-danger" : "text-mint"
          }`}
        >
          {collapseEmbeddedHomePaths(oauthMessage!)}
        </p>
      )}
    </div>
  );
}
