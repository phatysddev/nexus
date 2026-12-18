import { FolderOpen, X } from "lucide-react";
import { Modal } from "../../../../components/ui";
import { revealArtifact } from "../../api";
import { formatFromMimeType } from "../../generative";
import { type GenerativeAgentWizardModel } from "../../hooks/useGenerativeAgentWizard";

export function ImagePreview({ model }: { model: GenerativeAgentWizardModel }) {
  const {
    imageModel, aspectRatio, outputFormat, testResult,
    setPreviewOpen, previewOpen, artifactFolder,
  } = model;
  return (
    <>
      {previewOpen && testResult?.imageDataUrl && (
        <Modal
          variant="preview"
          role="dialog"
          aria-modal="true"
          aria-label="Test image preview"
       >
          <div className="flex max-h-full w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-border-strong bg-surface">
            <div className="flex items-center justify-between border-b border-border-subtle px-4 py-3">
              <div className="min-w-0">
                <div className="text-sm font-medium text-primary">
                  Test Output Preview
                </div>
                <div className="truncate font-mono text-[11px] text-muted">
                  {testResult.artifactPath ?? artifactFolder}
                </div>
              </div>
              <button
                type="button"
                onClick={() => setPreviewOpen(false)}
                className="rounded-lg p-1.5 text-muted hover:bg-surface-elevated hover:text-primary"
              >
                <X className="h-4 w-4" strokeWidth={1.75} />
              </button>
            </div>
            <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto bg-canvas p-6">
              <img
                src={testResult.imageDataUrl}
                alt="Full test output preview"
                className="max-h-[70vh] rounded-lg object-contain"
              />
            </div>
            <div className="flex items-center justify-between gap-3 border-t border-border-subtle px-4 py-3 text-xs">
              <span className="font-mono text-secondary">
                {testResult.imageModel ?? imageModel} ·{" "}
                {formatFromMimeType(
                  testResult.imageMimeType,
                  outputFormat,
                )}{" "}
                · {aspectRatio}
              </span>
              {testResult.artifactPath && (
                <button
                  type="button"
                  onClick={() =>
                    void revealArtifact(testResult.artifactPath!)
                  }
                  className="inline-flex items-center gap-1.5 rounded-lg border border-border-strong bg-canvas px-3 py-1.5 font-medium text-primary hover:bg-surface-elevated"
                >
                  <FolderOpen
                    className="h-3.5 w-3.5"
                    strokeWidth={1.75}
                  />
                  Reveal in folder
                </button>
              )}
            </div>
          </div>
        </Modal>
      )}
    </>
  );
}
