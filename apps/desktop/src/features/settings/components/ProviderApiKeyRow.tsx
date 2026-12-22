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
}: ProviderApiKeyRowProps) {
  return (
    <div className="space-y-3 py-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="text-[13.5px] font-medium text-primary">API key</div>
          <div className="mt-0.5 truncate font-mono text-xs text-muted">
            {clearApiKey
              ? "Will be removed from auth.json on save"
              : provider.maskedKey
                ? `${provider.maskedKey} · ${provider.keySource ?? "auth.json"} · 0600`
                : "Not configured"}
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-2 text-xs">
          {!clearApiKey && (
            <button
              type="button"
              onClick={() => {
                const next = !editingKey;
                setEditingKey(next);
                if (next) requestAnimationFrame(() => inputRef.current?.focus());
              }}
              className="rounded-md px-2 py-1 text-secondary transition-colors hover:bg-surface-elevated/60 hover:text-primary"
            >
              {editingKey ? "Done" : provider.maskedKey ? "Edit" : "Add key"}
            </button>
          )}
          {(provider.maskedKey || clearApiKey) && (
            <button
              type="button"
              onClick={() => {
                setClearApiKey(!clearApiKey);
                setEditingKey(false);
                setApiKey("");
              }}
              className={`rounded-md px-2 py-1 transition-colors hover:bg-surface-elevated/60 ${
                clearApiKey
                  ? "text-secondary hover:text-primary"
                  : "text-muted hover:text-danger"
              }`}
            >
              {clearApiKey ? "Undo" : "Remove"}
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
