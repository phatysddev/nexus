import { useState } from "react";
import type { Project, SaveProjectInput, WorkspaceAccess } from "../../../types";
import { deleteProject, isTauriRuntime, pickDirectory, saveProject } from "../api";
import type { ProjectsViewProps } from "../projects";

export function useProjects({
  projects,
  memories,
  onRefreshProjects,
  onRefreshMemories,
}: ProjectsViewProps) {
  const [search, setSearch] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(
    () => projects[0]?.id ?? null,
  );
  const [modalOpen, setModalOpen] = useState(false);
  const [editing, setEditing] = useState<Project | null>(null);
  const [name, setName] = useState("");
  const [rootPath, setRootPath] = useState("");
  const [defaultAccess, setDefaultAccess] = useState<WorkspaceAccess>("read_only");
  const [description, setDescription] = useState("");
  const [brainDoc, setBrainDoc] = useState("");
  const [createBrainDoc, setCreateBrainDoc] = useState(true);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const filteredProjects = projects.filter((p) => {
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return (
      p.name.toLowerCase().includes(q) ||
      p.id.toLowerCase().includes(q) ||
      p.rootPath.toLowerCase().includes(q) ||
      p.description.toLowerCase().includes(q)
    );
  });

  const activeProject =
    projects.find((p) => p.id === selectedId) ?? projects[0] ?? null;

  const projectMemories = memories.filter((m) => m.scope === "projects");

  function openCreateModal() {
    setEditing(null);
    setName("");
    setRootPath("");
    setDefaultAccess("read_only");
    setDescription("");
    setBrainDoc("");
    setCreateBrainDoc(true);
    setError(null);
    setModalOpen(true);
  }

  function openEditModal(project: Project) {
    setEditing(project);
    setName(project.name);
    setRootPath(project.rootPath);
    setDefaultAccess(project.defaultAccess);
    setDescription(project.description);
    setBrainDoc(project.brainDoc ?? "");
    setCreateBrainDoc(false);
    setError(null);
    setModalOpen(true);
  }

  function closeModal() {
    setModalOpen(false);
    setError(null);
  }

  async function handleBrowseDirectory() {
    if (!isTauriRuntime()) return;
    setError(null);
    try {
      const picked = await pickDirectory();
      if (picked) {
        setRootPath(picked);
        if (!name.trim()) {
          const base = picked.split(/[\\/]/).filter(Boolean).pop();
          if (base) setName(base);
        }
      }
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleSaveProject() {
    if (!isTauriRuntime()) return;
    setSaving(true);
    setError(null);
    try {
      const payload: SaveProjectInput = {
        id: editing?.id ?? null,
        name: name.trim(),
        rootPath: rootPath.trim(),
        defaultAccess,
        description: description.trim(),
        brainDoc: brainDoc.trim() || null,
        linkedAgents: editing?.linkedAgents ?? [],
        createBrainDoc,
      };
      const saved = await saveProject(payload);
      await onRefreshProjects();
      if (createBrainDoc) {
        await onRefreshMemories();
      }
      setSelectedId(saved.id);
      setModalOpen(false);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleDeleteProject(project: Project) {
    if (!isTauriRuntime()) return;
    setDeleting(true);
    setError(null);
    try {
      await deleteProject(project.id);
      await onRefreshProjects();
      setSelectedId((prev) => (prev === project.id ? null : prev));
    } catch (e) {
      setError(String(e));
    } finally {
      setDeleting(false);
    }
  }

  return {
    projects,
    filteredProjects,
    activeProject,
    projectMemories,
    search,
    setSearch,
    selectedId,
    setSelectedId,
    modalOpen,
    editing,
    name,
    setName,
    rootPath,
    setRootPath,
    defaultAccess,
    setDefaultAccess,
    description,
    setDescription,
    brainDoc,
    setBrainDoc,
    createBrainDoc,
    setCreateBrainDoc,
    saving,
    deleting,
    error,
    openCreateModal,
    openEditModal,
    closeModal,
    handleBrowseDirectory,
    handleSaveProject,
    handleDeleteProject,
  };
}

export type ProjectsModel = ReturnType<typeof useProjects>;
