import { useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import { revealArtifact } from "../api";

export function useArtifacts(setError: (message: string) => void) {
  const toast = useToast();
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [previewImage, setPreviewImage] = useState<{
    url: string;
    title: string;
  } | null>(null);

  async function handleReveal(path: string) {
    try {
      await revealArtifact(path);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleCopyPath(msgId: string, path: string) {
    try {
      await navigator.clipboard.writeText(path);
      setCopiedId(msgId);
      toast.success("Copied path to clipboard");
      window.setTimeout(() => {
        setCopiedId((cur) => (cur === msgId ? null : cur));
      }, 2000);
    } catch (e) {
      const message = String(e);
      setError(message);
      toast.error(message);
    }
  }

  return { copiedId, previewImage, setPreviewImage, handleCopyPath, handleReveal };
}
