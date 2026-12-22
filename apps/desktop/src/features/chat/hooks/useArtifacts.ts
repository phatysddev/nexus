import { useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import { isTauriRuntime, pickSavePath, revealArtifact, saveArtifactAs } from "../api";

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

  async function handleExportArtifact(filePath: string) {
    if (!isTauriRuntime()) return;
    const baseName = filePath.split(/[/\\]/).pop() ?? "artifact.png";
    const defaultName = baseName.replace(/(\.[^.]+)$/, "-export$1");
    try {
      const selected = await pickSavePath(defaultName);
      if (!selected) return;
      const saved = await saveArtifactAs(filePath, selected.path, selected.token);
      await handleReveal(saved);
    } catch (e) {
      setError(String(e));
    }
  }

  return { copiedId, previewImage, setPreviewImage, handleCopyPath, handleReveal, handleExportArtifact };
}
