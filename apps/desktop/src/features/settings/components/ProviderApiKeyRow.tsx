import { ShieldCheck } from "lucide-react";
import type { RefObject } from "react";
import type { ProviderStatus } from "../../../types/settings";

interface ProviderApiKeyRowProps {
  provider: ProviderStatus;
  inputRef: RefObject<HTMLInputElement | null>;
  apiKey: string;
  setApiKey: (value: string) => void;
  editingKey: boolean;
  setEditingKey: (value: boolean) => void;
  showKey: boolean;
  setShowKey: (value: boolean) => void;
  clearApiKey: boolean;
  setClearApiKey: (value: boolean) => void;
  clearingKey: boolean;
  onClearKey: () => void;
}

export function ProviderApiKeyRow({
  provider,
  inputRef,
  apiKey,
  setApiKey,
  editingKey,
  setEditingKey,
  showKey,
  setShowKey,
  clearApiKey,
  setClearApiKey,
  clearingKey,
  onClearKey,
}: ProviderApiKeyRowProps) {
  const hasAuthJsonKey =
    provider.keySource === "auth.json" && Boolean(provider.maskedKey);
  const keySummary = clearApiKey
    ? "Will be removed from auth.json on save"
    : provider.maskedKey
      ? provider.keySource === "auth.json"
        ? `${provider.maskedKey} · auth.json · 0600`
        : provider.keySource
          ? `${provider.maskedKey} · ${provider.keySource}`
          : provider.maskedKey
      : "Not configured";

  return (
    <div className="space-y-3 py-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="text-[13.5px] font-medium text-primary">API key</div>
          <div className="mt-0.5 truncate font-mono text-xs text-muted">
            {keySummary}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-2 text-xs">
          {!clearApiKey && (
            <button
              type="button"
              disabled={clearingKey}
              onClick={() => {
                const next = !editingKey;
                setEditingKey(next);
                if (next) requestAnimationFrame(() => inputRef.current?.focus());
              }}
              className="rounded-md px-2 py-1 text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary disabled:opacity-45"
            >
              {editingKey ? "Done" : provider.maskedKey ? "Edit" : "Add key"}
            </button>
          )}
          {hasAuthJsonKey && !clearApiKey && (
            <button
              type="button"
              disabled={clearingKey}
              onClick={onClearKey}
              className="rounded-md px-2 py-1 text-muted transition-colors hover:bg-surface-elevated/60 hover:text-danger disabled:opacity-45"
            >
              {clearingKey ? "Clearing…" : "Clear key"}
            </button>
          )}
          {clearApiKey && (
            <button
              type="button"
              onClick={() => {
                setClearApiKey(false);
                setEditingKey(false);
                setApiKey("");
              }}
              className="rounded-md px-2 py-1 text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
            >
              Undo
            </button>
          )}
        </div>
      </div>

      {editingKey && !clearApiKey && (
        <div className="space-y-2">
          <div className="flex items-center gap-2">
            <input
              ref={inputRef}
              type={showKey ? "text" : "password"}
              value={apiKey}
              onChange={(e) => setApiKey(e.target.value)}
              placeholder={
                provider.id === "anthropic"
                  ? "sk-ant-..."
                  : provider.id === "gemini"
                    ? "AIza..."
                    : "sk-..."
              }
              className="h-8 min-w-0 flex-1 rounded-lg border border-border-subtle bg-surface-recessed px-3 font-mono text-xs text-primary placeholder:text-muted outline-none focus:border-border-strong"
            />
            <button
              type="button"
              onClick={() => setShowKey(!showKey)}
              className="h-8 shrink-0 rounded-lg px-2.5 text-xs text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
            >
              {showKey ? "Hide" : "Reveal"}
            </button>
          </div>
          <p className="flex items-center gap-1.5 text-[11px] text-muted">
            <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-mint" strokeWidth={1.75} />
            <span>
              Saved to <code className="font-mono">auth.json</code> with{" "}
              <code className="font-mono">0600</code> permissions. Leave blank to keep existing key.
            </span>
          </p>
        </div>
      )}
    </div>
  );
}
