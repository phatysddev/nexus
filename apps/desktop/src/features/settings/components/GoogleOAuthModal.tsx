import { useEffect, useRef, useState, type ChangeEvent } from "react";
import { AlertTriangle, ExternalLink, KeyRound, LogOut, Upload, X } from "lucide-react";
import { SlideOverDrawer, StatusPill } from "../../../components/ui";
import { parseGoogleCredentialsJson } from "../googleCredentials";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";

export function GoogleOAuthModal({ model }: { model: PluginsConnectionsModel }) {
  const {
    googleAuth,
    oauthPending,
    oauthMessage,
    setGoogleModalOpen,
    handleStartGoogleOAuth,
    handleDisconnectGoogleOAuth,
  } = model;

  const [clientId, setClientId] = useState(googleAuth.clientId ?? "");
  const [clientSecret, setClientSecret] = useState("");
  const [importNote, setImportNote] = useState<{
    tone: "mint" | "amber" | "danger";
    text: string;
  } | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (googleAuth.clientId && !clientId) setClientId(googleAuth.clientId);
  }, [googleAuth.clientId, clientId]);

  const isReauth = googleAuth.reauthRequired;
  const isConnected = googleAuth.connected;
  const missingSecretWarning =
    Boolean(clientId.trim()) &&
    !clientSecret.trim() &&
    !googleAuth.hasClientSecret;
  const showOauthMessage =
    Boolean(oauthMessage) &&
    (oauthPending || oauthMessage!.startsWith("Error"));

  async function handleImportJson(event: ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    try {
      const result = parseGoogleCredentialsJson(await file.text());
      if ("error" in result) {
        setImportNote({ tone: "danger", text: result.error });
        return;
      }
      setClientId(result.clientId);
      setClientSecret(result.clientSecret);
      setImportNote(
        result.warning
          ? { tone: "amber", text: result.warning }
          : {
              tone: "mint",
              text: "Loaded OAuth credentials from JSON (held in memory until you connect).",
            },
      );
    } catch {
      setImportNote({
        tone: "danger",
        text: "Could not read the selected JSON file.",
      });
    }
  }

  return (
    <SlideOverDrawer
      label="Google Workspace OAuth"
      width={480}
      animated
      onRequestClose={() => setGoogleModalOpen(false)}
    >
      <div className="flex items-start justify-between gap-3 border-b border-border-subtle px-5 py-4">
        <div className="min-w-0">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-[15px] font-semibold text-primary">
              Google Workspace OAuth 2.0
            </h3>
            {isReauth ? (
              <StatusPill tone="amber" dot label="Re-authenticate" />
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
              <StatusPill tone="neutral" label="PKCE Loopback" />
            )}
          </div>
          <p className="mt-1 text-xs text-secondary">
            Authorize Gmail (read &amp; draft), Sheets, Drive, and Calendar with
            least-privilege scopes.
          </p>
        </div>
        <button
          type="button"
          onClick={() => setGoogleModalOpen(false)}
          className="rounded-lg p-1.5 text-muted transition-colors hover:bg-surface-elevated hover:text-primary"
          aria-label="Close drawer"
        >
          <X className="h-4 w-4" strokeWidth={1.75} />
        </button>
      </div>

      <div className="flex-1 space-y-4 overflow-y-auto px-5 py-4">
        {isReauth && (
          <div className="flex items-start gap-2.5 rounded-lg border border-amber/30 bg-amber-bg px-3.5 py-2.5 text-xs text-amber">
            <AlertTriangle
              className="mt-0.5 h-4 w-4 shrink-0"
              strokeWidth={1.75}
            />
            <div>
              Google returned <span className="font-mono">invalid_grant</span>{" "}
              or is missing required scopes. Click{" "}
              <span className="font-semibold">Re-authenticate</span> to issue a
              fresh PKCE grant.
            </div>
          </div>
        )}

        <div className="space-y-3 rounded-xl border border-border-subtle bg-canvas p-4">
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-medium text-primary">
              Desktop OAuth Client
            </span>
            <input
              ref={fileInputRef}
              type="file"
              accept=".json,application/json"
              className="hidden"
              onChange={(e) => void handleImportJson(e)}
            />
            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-2.5 py-1 text-[11px] font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
            >
              <Upload className="h-3 w-3" strokeWidth={1.75} />
              <span>Import credentials.json</span>
            </button>
          </div>

          {importNote && (
            <p
              role="status"
              className={`rounded-lg border px-2.5 py-1.5 text-[11px] ${
                importNote.tone === "danger"
                  ? "border-danger/30 bg-danger-bg text-danger"
                  : importNote.tone === "amber"
                    ? "border-amber/30 bg-amber-bg text-amber"
                    : "border-mint/30 bg-mint-bg text-mint"
              }`}
            >
              {importNote.text}
            </p>
          )}

          <div>
            <label className="block text-xs font-medium text-secondary">
              Google OAuth Desktop Client ID
            </label>
            <input
              type="text"
              value={clientId}
              onChange={(e) => setClientId(e.target.value)}
              placeholder="1234567890-abc.apps.googleusercontent.com"
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-2 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
            />
          </div>

          <div>
            <label className="block text-xs font-medium text-secondary">
              Client Secret{" "}
              <span className="text-[11px] font-normal text-muted">
                (required for Google Cloud Desktop clients)
              </span>
            </label>
            <input
              type="password"
              value={clientSecret}
              onChange={(e) => setClientSecret(e.target.value)}
              placeholder={
                googleAuth.hasClientSecret
                  ? "•••••••• (saved in auth.json; leave blank to keep)"
                  : "GOCSPX-... (from Google Cloud Desktop OAuth JSON)"
              }
              className="mt-1 w-full rounded-lg border border-border-subtle bg-surface px-3 py-2 font-mono text-xs text-primary placeholder:text-muted focus:border-border-strong focus:outline-none"
            />
            {missingSecretWarning && (
              <p className="mt-1 text-[11px] text-amber">
                Google Cloud Desktop OAuth clients require a Client Secret for
                token exchange.
              </p>
            )}
          </div>

          <div className="rounded-lg border border-border-subtle bg-surface px-3 py-2.5 text-[11px] leading-relaxed text-secondary">
            <div className="font-medium text-primary">Setup Hint</div>
            Enable <span className="font-mono text-primary">Gmail API</span>,{" "}
            <span className="font-mono text-primary">Google Sheets API</span>,{" "}
            <span className="font-mono text-primary">Google Drive API</span>,
            and{" "}
            <span className="font-mono text-primary">Google Calendar API</span>{" "}
            in Google Cloud Console, then create a{" "}
            <span className="font-mono text-primary">Desktop app</span> OAuth
            2.0 Client ID. Once connected, enabled Google plugins switch from{" "}
            <span className="font-mono text-primary">Mock</span> to{" "}
            <span className="font-mono text-primary">Live OAuth</span> and
            become available in Chat &amp; Agents. Tokens are stored locally in{" "}
            <span className="font-mono text-primary">
              ~/.config/nexus/auth.json
            </span>{" "}
            (<span className="font-mono text-primary">0600</span>).
          </div>
        </div>

        {googleAuth.grantedScopes.length > 0 && (
          <div className="space-y-1.5 rounded-xl border border-border-subtle bg-canvas p-3.5">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Granted Scopes
            </div>
            <div className="flex flex-wrap gap-1.5">
              {googleAuth.grantedScopes.map((s) => (
                <span
                  key={s}
                  className="rounded-full border border-border-subtle bg-surface px-2.5 py-0.5 font-mono text-[11px] text-secondary"
                >
                  {s}
                </span>
              ))}
            </div>
          </div>
        )}

        {showOauthMessage && (
          <div
            role="status"
            className={`rounded-lg border px-3 py-2 font-mono text-xs ${
              oauthMessage!.startsWith("Error")
                ? "border-danger/30 bg-danger-bg text-danger"
                : "border-mint/30 bg-mint-bg text-mint"
            }`}
          >
            {oauthMessage}
          </div>
        )}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border-subtle px-5 py-3.5">
        <div>
          {(isConnected || isReauth) && (
            <button
              type="button"
              disabled={oauthPending}
              onClick={() => void handleDisconnectGoogleOAuth()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-danger/30 bg-danger-bg px-3 py-1.5 text-xs font-medium text-danger transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              <LogOut className="h-3.5 w-3.5" strokeWidth={1.75} />
              <span>Disconnect</span>
            </button>
          )}
        </div>
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={() => setGoogleModalOpen(false)}
            className="rounded-lg border border-border-subtle bg-canvas px-3.5 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
          >
            Close
          </button>
          <button
            type="button"
            disabled={oauthPending || !clientId.trim()}
            onClick={() => void handleStartGoogleOAuth(clientId, clientSecret)}
            className={`inline-flex items-center gap-1.5 rounded-lg px-4 py-1.5 text-xs font-semibold transition-opacity disabled:opacity-50 ${
              isReauth
                ? "bg-amber text-amber-text hover:opacity-90"
                : "bg-mint text-mint-text hover:opacity-90"
            }`}
          >
            {oauthPending ? (
              <span>Waiting for browser…</span>
            ) : (
              <>
                <KeyRound className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>
                  {isReauth
                    ? "Re-authenticate"
                    : isConnected
                      ? "Reconnect Google Account"
                      : "Connect Google Account"}
                </span>
                <ExternalLink className="h-3 w-3" strokeWidth={1.75} />
              </>
            )}
          </button>
        </div>
      </div>
    </SlideOverDrawer>
  );
}
