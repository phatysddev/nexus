import { useCallback, useEffect, useRef, useState } from "react";
import { type BrainScope } from "../../../types";
import { deleteMemory, isTauriRuntime, saveMemory } from "../api";
import { collapseBrainPath, type KnowledgeViewProps, type MemoryTab } from "../knowledge";
import { useBrainSearch } from "./useBrainSearch";

export function useKnowledge(props: KnowledgeViewProps) {
  const { memories, configDir, onRefreshMemories, onOpenSearchSettings } = props;
  const [tab, setTab] = useState<MemoryTab>("all");
  const [search, setSearch] = useState("");
  const [selectedPath, setSelectedPath] = useState<string | null>(null);
  const [drawerMode, setDrawerMode] = useState<"preview" | "edit">("preview");
  const [editorContent, setEditorContent] = useState("");
  const [creating, setCreating] = useState(false);
  const [newScope, setNewScope] = useState<BrainScope>("personal");
  const [newFilename, setNewFilename] = useState("");
  const [newContent, setNewContent] = useState("# New Memory\n\n");
  const [confirmingDelete, setConfirmingDelete] = useState(false);
  const [confirmingDiscard, setConfirmingDiscard] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const searchInputRef = useRef<HTMLInputElement>(null);
  const inTauri = isTauriRuntime();
  const brainDirDisplay = collapseBrainPath(configDir);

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

  const activeEntry = creating ? null : memories.find((m) => m.path === selectedPath) ?? null;
  const drawerOpen = creating || activeEntry !== null;
  const dirty = Boolean(activeEntry && editorContent !== activeEntry.content);
  const hasUnsavedChanges = creating
    ? Boolean(newFilename.trim() || newContent.trim() !== "# New Memory")
    : dirty;

  useEffect(() => {
    setEditorContent(activeEntry?.content ?? "");
    setConfirmingDelete(false);
    setConfirmingDiscard(false);
  }, [activeEntry?.path, activeEntry?.content]);

  const forceCloseDrawer = useCallback(() => {
    setSelectedPath(null);
    setCreating(false);
    setConfirmingDiscard(false);
    setConfirmingDelete(false);
    setError(null);
  }, []);

  const requestCloseDrawer = useCallback(() => {
    if (hasUnsavedChanges) setConfirmingDiscard(true);
    else forceCloseDrawer();
  }, [forceCloseDrawer, hasUnsavedChanges]);

  const openMemory = useCallback((path: string) => {
    setError(null);
    setCreating(false);
    setSelectedPath(path);
    setDrawerMode("preview");
    setConfirmingDiscard(false);
    setConfirmingDelete(false);
  }, []);

  const openCreateDrawer = useCallback(() => {
    setError(null);
    setSelectedPath(null);
    setCreating(true);
    setDrawerMode("edit");
    setNewScope(tab === "all" ? "personal" : tab);
    setNewFilename("");
    setNewContent("# New Memory\n\n");
    setConfirmingDiscard(false);
    setConfirmingDelete(false);
  }, [tab]);

  const handleSaveExisting = useCallback(async () => {
    if (!activeEntry) return;
    if (!inTauri) {
      setError("Saving memories requires the Tauri desktop runtime.");
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await saveMemory({ path: activeEntry.path, content: editorContent });
      await onRefreshMemories();
      await refreshIndexStatus();
      setDrawerMode("preview");
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, [activeEntry, editorContent, inTauri, onRefreshMemories, refreshIndexStatus]);

  const handleCreateMemory = useCallback(async () => {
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
      if (tab !== "all" && tab !== newScope) setTab(newScope);
      setCreating(false);
      setSelectedPath(created.path);
      setDrawerMode("preview");
      setNewFilename("");
      setNewContent("# New Memory\n\n");
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  }, [inTauri, newContent, newFilename, newScope, onRefreshMemories, refreshIndexStatus, tab]);

  const handleDelete = useCallback(async () => {
    if (!activeEntry) return;
    if (!inTauri) {
      setError("Deleting memories requires the Tauri desktop runtime.");
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await deleteMemory(activeEntry.path);
      forceCloseDrawer();
      await onRefreshMemories();
      await refreshIndexStatus();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }, [activeEntry, forceCloseDrawer, inTauri, onRefreshMemories, refreshIndexStatus]);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (e.defaultPrevented || e.isComposing) return;
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "s") {
        if (drawerOpen && (creating || drawerMode === "edit")) {
          e.preventDefault();
          if (creating) void handleCreateMemory();
          else if (dirty) void handleSaveExisting();
        }
        return;
      }
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key === "Escape" && drawerOpen) {
        e.preventDefault();
        requestCloseDrawer();
        return;
      }
      const inEditable =
        e.target instanceof Element &&
        e.target.closest("input, textarea, select, [contenteditable], dialog, [role='dialog']");
      if (inEditable) return;
      if (e.key === "/") {
        e.preventDefault();
        searchInputRef.current?.focus();
      } else if ((e.key === "n" || e.key === "N") && !drawerOpen) {
        e.preventDefault();
        openCreateDrawer();
      } else if ((e.key === "e" || e.key === "E") && activeEntry && drawerMode === "preview") {
        e.preventDefault();
        setDrawerMode("edit");
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    activeEntry, creating, dirty, drawerMode, drawerOpen,
    handleCreateMemory, handleSaveExisting, openCreateDrawer, requestCloseDrawer,
  ]);

  return {
    ...props, onOpenSearchSettings, onRefreshMemories,
    tab, setTab, search, setSearch, searchInputRef,
    selectedPath, drawerMode, setDrawerMode, drawerOpen,
    editorContent, setEditorContent, creating,
    newScope, setNewScope, newFilename, setNewFilename, newContent, setNewContent,
    confirmingDelete, setConfirmingDelete, confirmingDiscard, setConfirmingDiscard,
    busy, error, brainDirDisplay, scopeCounts, filtered, activeEntry,
    indexStatus, reindexing, searching, searchHits, inTauri, dirty, hasUnsavedChanges,
    openMemory, openCreateDrawer, requestCloseDrawer, forceCloseDrawer,
    handleReindex, handleSaveExisting, handleCreateMemory, handleDelete,
  };
}

export type KnowledgeModel = ReturnType<typeof useKnowledge>;
