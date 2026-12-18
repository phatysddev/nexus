import { useEffect, useState } from "react";
import { type BrainScope } from "../../../types";
import { deleteMemory, isTauriRuntime, saveMemory } from "../api";
import { type KnowledgeViewProps, type MemoryTab } from "../knowledge";
import { useBrainSearch } from "./useBrainSearch";

export function useKnowledge({
  memories,
  configDir,
  onRefreshMemories,
  onOpenSearchSettings,
}: KnowledgeViewProps) {
  const [tab, setTab] = useState<MemoryTab>("all");
  const [search, setSearch] = useState("");
  const [selectedPath, setSelectedPath] = useState<string | null>(
    () => memories[0]?.path ?? null,
  );
  const [editorContent, setEditorContent] = useState("");
  const [creating, setCreating] = useState(false);
  const [newScope, setNewScope] = useState<BrainScope>("personal");
  const [newFilename, setNewFilename] = useState("");
  const [newContent, setNewContent] = useState("# New Memory\n\n");
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const inTauri = isTauriRuntime();
  const brainDirDisplay = configDir
    ? `${configDir.replace(/\/+$/, "")}/brain/`
    : "~/.config/nexus/brain/";

  const {
    indexStatus,
    reindexing,
    searching,
    searchHits,
    refreshIndexStatus,
    handleReindex,
  } = useBrainSearch({
    inTauri,
    search,
    tab,
    onRefreshMemories,
    onError: setError,
  });

  const scopeCounts: Record<MemoryTab, number> = {
    all: memories.length,
    personal: memories.filter((m) => m.scope === "personal").length,
    agents: memories.filter((m) => m.scope === "agents").length,
    projects: memories.filter((m) => m.scope === "projects").length,
  };

  const filtered = memories.filter((m) => {
    if (tab !== "all" && m.scope !== tab) return false;
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return (
      m.path.toLowerCase().includes(q) ||
      m.title.toLowerCase().includes(q) ||
      m.content.toLowerCase().includes(q)
    );
  });

  const activeEntry =
    memories.find((m) => m.path === selectedPath) ??
    filtered.find((m) => m.path === selectedPath) ??
    filtered[0] ??
    null;

  useEffect(() => {
    setEditorContent(activeEntry?.content ?? "");
    setConfirmingDelete(false);
  }, [activeEntry?.path, activeEntry?.content]);

  function handleToggleCreate() {
    setError(null);
    setCreating((prev) => {
      const next = !prev;
      if (next && tab !== "all") {
        setNewScope(tab);
      }
      return next;
    });
  }

  async function handleSaveExisting() {
    if (!activeEntry) return;
    if (!inTauri) {
      setError("Saving memories requires the Tauri desktop runtime.");
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await saveMemory({
        path: activeEntry.path,
        content: editorContent,
      });
      await onRefreshMemories();
      await refreshIndexStatus();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  async function handleCreateMemory(e: React.FormEvent) {
    e.preventDefault();
    if (!newFilename.trim()) return;
    if (!inTauri) {
      setError("Creating memories requires the Tauri desktop runtime.");
      return;
    }
    setError(null);
    setBusy(true);
    try {
      const created = await saveMemory({
        scope: newScope,
        filename: newFilename.trim(),
        content: newContent,
      });
      await onRefreshMemories();
      await refreshIndexStatus();
      if (tab !== "all" && tab !== newScope) {
        setTab(newScope);
      }
      setSelectedPath(created.path);
      setCreating(false);
      setNewFilename("");
      setNewContent("# New Memory\n\n");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function handleDelete() {
    if (!activeEntry) return;
    if (!inTauri) {
      setError("Deleting memories requires the Tauri desktop runtime.");
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await deleteMemory(activeEntry.path);
      setConfirmingDelete(false);
      setSelectedPath(null);
      await onRefreshMemories();
      await refreshIndexStatus();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const dirty = Boolean(activeEntry && editorContent !== activeEntry.content);

  return {
    onRefreshMemories,
    onOpenSearchSettings,
    tab,
    setTab,
    search,
    setSearch,
    selectedPath,
    setSelectedPath,
    setEditorContent,
    editorContent,
    setCreating,
    creating,
    setNewScope,
    newScope,
    newFilename,
    setNewFilename,
    newContent,
    setNewContent,
    setConfirmingDelete,
    confirmingDelete,
    busy,
    error,
    brainDirDisplay,
    scopeCounts,
    filtered,
    activeEntry,
    indexStatus,
    reindexing,
    searching,
    searchHits,
    inTauri,
    handleToggleCreate,
    handleReindex,
    handleSaveExisting,
    handleCreateMemory,
    handleDelete,
    dirty,
  };
}

export type KnowledgeModel = ReturnType<typeof useKnowledge>;
