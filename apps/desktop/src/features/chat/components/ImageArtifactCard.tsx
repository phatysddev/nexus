import { Check, Copy, ExternalLink, FolderOpen } from "lucide-react";
import { Button } from "../../../components/ui";
import { type UiMessage } from "../chat";
import { type ChatModel } from "../hooks/useChat";
import { VariantGridCard } from "./VariantGridCard";

export function ImageArtifactCard({ model, msg }: { model: ChatModel; msg: UiMessage }) {
  const {
    copiedId, setPreviewImage,
    handleReveal, handleCopyPath,
  } = model;
  const isCopied = copiedId === msg.id;
  if (msg.variants && msg.variants.length > 0) {
    return <VariantGridCard model={model} msg={msg} />;
  }
  return (
    <>
      {msg.imageDataUrl && (
        <div className="mt-3.5 overflow-hidden rounded-xl border border-border-subtle bg-canvas">
          <div className="flex items-center justify-center bg-[radial-gradient(var(--border-subtle)_1px,transparent_1px)] p-3 [background-size:14px_14px]">
            <img
              src={msg.imageDataUrl}
              alt={msg.enhancedPrompt ?? "Generated artifact"}
              className="max-h-96 rounded-lg object-contain"
            />
          </div>

          <div className="space-y-2.5 border-t border-border-subtle bg-surface px-3.5 py-3 text-xs">
            {msg.artifactPath && (
              <div
                className="truncate font-mono text-[11px] text-muted"
                title={msg.artifactPath}
              >
                {msg.artifactPath}
              </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                {msg.artifactPath && (
                  <>
                    <Button
                      onClick={() =>
                        void handleReveal(msg.artifactPath!)
                      }
                      variant="compact"
                   >
                      <FolderOpen
                        className="h-3 w-3 text-mint"
                        strokeWidth={1.75}
                      />
                      Open folder
                    </Button>

                    <Button
                      onClick={() =>
                        void handleCopyPath(
                          msg.id,
                          msg.artifactPath!,
                        )
                      }
                      variant="compact"
                   >
                      {isCopied ? (
                        <Check
                          className="h-3 w-3 text-mint"
                          strokeWidth={1.75}
                        />
                      ) : (
                        <Copy
                          className="h-3 w-3"
                          strokeWidth={1.75}
                        />
                      )}
                      {isCopied ? "Copied" : "Copy path"}
                    </Button>
                  </>
                )}


              </div>

              <Button
                onClick={() =>
                  setPreviewImage({
                    url: msg.imageDataUrl!,
                    title:
                      msg.enhancedPrompt ?? "Generated Artifact",
                  })
                }
                variant="compact"
             >
                <ExternalLink
                  className="h-3 w-3"
                  strokeWidth={1.75}
                />
                Open preview
              </Button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
