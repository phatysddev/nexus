import { X } from "lucide-react";
import { Modal } from "../../../components/ui";
import { type ChatModel } from "../hooks/useChat";

export function ImageLightbox({ model }: { model: ChatModel }) {
  const { setPreviewImage, previewImage } = model;
  return (
    <>
      {previewImage && (
        <Modal
          variant="image"
          onClick={() => setPreviewImage(null)}
       >
          <div
            className="max-h-full max-w-4xl overflow-hidden rounded-xl border border-border-strong bg-surface"
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-center justify-between gap-4 border-b border-border-subtle px-4 py-3">
              <span className="truncate text-xs font-medium text-primary">
                {previewImage.title}
              </span>
              <button
                type="button"
                onClick={() => setPreviewImage(null)}
                className="rounded-lg p-1 text-secondary hover:bg-surface-elevated hover:text-primary"
              >
                <X className="h-4 w-4" strokeWidth={1.75} />
              </button>
            </div>
            <div className="flex items-center justify-center bg-canvas p-4">
              <img
                src={previewImage.url}
                alt={previewImage.title}
                className="max-h-[75vh] object-contain"
              />
            </div>
          </div>
        </Modal>
      )}
    </>
  );
}
