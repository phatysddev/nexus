import { useMemo } from "react";
import { useToast } from "../../../app/ToastProvider";
import { type McpServerMode, type McpServerSummary } from "../../../types";
import {
  disconnectGoogleOAuth,
  listMcpTools,
  setPluginMode,
  startGoogleOAuth,
  updateMcpServerConfig,
} from "../api";
import { localToolDisplayInfo } from "../components/pluginIcons";
import {
  COMING_LATER_CLOUD,
  LOCAL_TOOLS,
  buildDraft,
  buildEmptyStdioDraft,
  draftToUpdateInput,
  honestServerStatus,
  isGoogleWorkspaceServer,
} from "../plugins";
import { useConnections } from "./useConnections";

const SERVER_ID_PATTERN = /^[a-z0-9][a-z0-9-_]*$/i;

export function usePluginsConnections() {
  const connections = useConnections();
  const toast = useToast();
  const {
    inTauri, setServers, servers, googleAuth, setGoogleAuth,
    builtinTools, localBuiltinsEnabled,
    statusFilter, searchQuery,
    creatingServer, setCreatingServer,
    setManagingServer, setDraft, draft,
    setModalTools, setLoadingTools, setToolsError, setSaving,
    setSaveMessage, setOauthPending, setOauthMessage, setGoogleModalOpen,
    setSwitchingModeId, refreshServers,
  } = connections;

  function openCreateServerModal() {
    setCreatingServer(true);
    setManagingServer(null);
    setDraft(buildEmptyStdioDraft());
    setSaveMessage(null);
    setToolsError(null);
    setModalTools([]);
    setLoadingTools(false);
  }

  async function openManageModal(server: McpServerSummary) {
    setCreatingServer(false);
    setManagingServer(server);
    setDraft(buildDraft(server));
    setSaveMessage(null);
    setToolsError(null);
    setModalTools([]);

    if (!inTauri) {
      setModalTools(
        Object.entries(server.permissions).map(([name, permission]) => ({
          name,
          description: `Configured tool policy for ${name}.`,
          inputSchema: {},
          permission,
        })),
      );
      return;
    }

    if (!server.enabled) {
      setModalTools(
        Object.entries(server.permissions).map(([name, permission]) => ({
          name,
          description: "Server is disabled; enable to discover live MCP tools.",
          inputSchema: {},
          permission,
        })),
      );
      return;
    }

    setLoadingTools(true);
    try {
      const tools = await listMcpTools(server.id);
      setModalTools(tools);
      setDraft((prev) => {
        if (!prev) return prev;
        const merged = { ...prev.permissions };
        for (const t of tools) {
          if (!(t.name in merged)) {
            merged[t.name] = t.permission;
          }
        }
        return { ...prev, permissions: merged };
      });
    } catch (err) {
      setToolsError(String(err));
      setModalTools(
        Object.entries(server.permissions).map(([name, permission]) => ({
          name,
          description: "Loaded from saved config permissions.",
          inputSchema: {},
          permission,
        })),
      );
    } finally {
      setLoadingTools(false);
    }
  }

  async function handleSaveDraft() {
    if (!draft) return;
    const trimmedId = draft.serverId.trim();
    if (creatingServer && !SERVER_ID_PATTERN.test(trimmedId)) {
      toast.error(
        "Server ID must start with a letter or number and contain only letters, numbers, hyphens, or underscores.",
      );
      return;
    }
    if (!inTauri) {
      toast.info("Saving configuration requires the Tauri desktop runtime.");
      return;
    }

    setSaving(true);
    setSaveMessage(null);
    try {
      const updated = await updateMcpServerConfig(draftToUpdateInput(draft));

      setServers((prev) =>
        prev.some((s) => s.id === updated.id)
          ? prev.map((s) => (s.id === updated.id ? updated : s))
          : [...prev, updated],
      );
      const wasCreating = creatingServer;
      setCreatingServer(false);
      setManagingServer(updated);
      setDraft(buildDraft(updated));
      toast.success(
        wasCreating
          ? `Added ${updated.label} MCP server`
          : `Saved ${updated.label} configuration`,
      );
    } catch (err) {
      toast.error(String(err));
    } finally {
      setSaving(false);
    }
  }

  async function handleStartGoogleOAuth(clientId: string, clientSecret: string) {
    if (!inTauri) {
      setOauthMessage("Google OAuth requires the Tauri desktop runtime.");
      return;
    }
    setOauthPending(true);
    setOauthMessage("Opening Google sign-in in your default browser…");
    try {
      const resp = await startGoogleOAuth({
        clientId: clientId.trim() || null,
        clientSecret: clientSecret.trim() || null,
      });
      setOauthMessage(
        `Waiting for callback on ${resp.redirectUri} (${resp.scopes.length} least-privilege scopes)…`,
      );
    } catch (err) {
      setOauthPending(false);
      setOauthMessage(`Error: ${String(err)}`);
    }
  }

  async function handleConnectGoogle() {
    if (googleAuth.clientIdConfigured) {
      await handleStartGoogleOAuth(googleAuth.clientId ?? "", "");
    } else {
      setOauthMessage(null);
      setGoogleModalOpen(true);
    }
  }

  async function handleDisconnectGoogleOAuth() {
    if (!inTauri) return;
    setOauthPending(true);
    setOauthMessage(null);
    try {
      const next = await disconnectGoogleOAuth();
      setGoogleAuth(next);
      setOauthMessage(null);
      toast.info("Disconnected Google Workspace account.");
      await refreshServers();
    } catch (err) {
      setOauthMessage(`Error: ${String(err)}`);
    } finally {
      setOauthPending(false);
    }
  }

  async function handleSetPluginMode(serverId: string, mode: McpServerMode) {
    if (!inTauri) {
      setServers((prev) =>
        prev.map((s) =>
          s.id === serverId ? { ...s, mode, synthetic: mode === "mock" } : s,
        ),
      );
      return;
    }
    setSwitchingModeId(serverId);
    try {
      const updated = await setPluginMode(serverId, mode);
      setServers((prev) =>
        prev.map((s) => (s.id === updated.id ? updated : s)),
      );
    } finally {
      setSwitchingModeId(null);
    }
  }

  async function handleToggleServerModeOrOff(
    server: McpServerSummary,
    nextValue: McpServerMode | "off",
  ) {
    if (nextValue === "off") {
      if (!inTauri) {
        setServers((prev) =>
          prev.map((s) =>
            s.id === server.id ? { ...s, enabled: false, status: "disabled" } : s,
          ),
        );
        return;
      }
      setSwitchingModeId(server.id);
      try {
        const updated = await updateMcpServerConfig(
          draftToUpdateInput({ ...buildDraft(server), enabled: false }),
        );
        setServers((prev) => prev.map((s) => (s.id === updated.id ? updated : s)));
      } finally {
        setSwitchingModeId(null);
      }
      return;
    }

    if (!server.enabled) {
      if (!inTauri) {
        setServers((prev) =>
          prev.map((s) =>
            s.id === server.id
              ? {
                  ...s,
                  enabled: true,
                  mode: nextValue,
                  synthetic: nextValue === "mock",
                  status: "connected",
                }
              : s,
          ),
        );
        return;
      }
      setSwitchingModeId(server.id);
      try {
        const updated = await updateMcpServerConfig(
          draftToUpdateInput({
            ...buildDraft(server),
            enabled: true,
            mode: nextValue,
            synthetic: nextValue === "mock",
          }),
        );
        setServers((prev) => prev.map((s) => (s.id === updated.id ? updated : s)));
      } finally {
        setSwitchingModeId(null);
      }
      return;
    }

    await handleSetPluginMode(server.id, nextValue);
  }

  const normalizedQuery = searchQuery.trim().toLowerCase();
  const builtinsEnabled = builtinTools?.enableBuiltinTools ?? localBuiltinsEnabled;
  const liveBuiltins = builtinTools?.tools ?? [];
  const hasLiveBuiltins = liveBuiltins.length > 0;

  const filteredServers = useMemo(() => {
    return servers.filter((s) => {
      const isConnected = honestServerStatus(s, googleAuth).live;
      if (statusFilter === "connected" && !isConnected) return false;
      if (statusFilter === "available" && isConnected) return false;
      if (!normalizedQuery) return true;
      const toolNames = Object.keys(s.permissions).join(" ").toLowerCase();
      return (
        s.label.toLowerCase().includes(normalizedQuery) ||
        s.id.toLowerCase().includes(normalizedQuery) ||
        s.description.toLowerCase().includes(normalizedQuery) ||
        toolNames.includes(normalizedQuery)
      );
    });
  }, [servers, googleAuth, statusFilter, normalizedQuery]);

  const googleServers = useMemo(
    () => filteredServers.filter((s) => isGoogleWorkspaceServer(s.id)),
    [filteredServers],
  );

  const customServers = useMemo(
    () => filteredServers.filter((s) => !isGoogleWorkspaceServer(s.id)),
    [filteredServers],
  );

  const filteredComingLater = useMemo(() => {
    if (statusFilter === "connected") return [];
    return COMING_LATER_CLOUD.filter((item) => {
      if (!normalizedQuery) return true;
      return (
        item.label.toLowerCase().includes(normalizedQuery) ||
        item.id.toLowerCase().includes(normalizedQuery) ||
        item.description.toLowerCase().includes(normalizedQuery)
      );
    });
  }, [statusFilter, normalizedQuery]);

  const filteredBuiltinTools = useMemo(() => {
    return liveBuiltins.filter((t) => {
      const isActiveAllowed = builtinsEnabled && t.permission === "allow";
      if (statusFilter === "connected" && !isActiveAllowed) return false;
      if (statusFilter === "available" && isActiveAllowed) return false;
      if (!normalizedQuery) return true;
      const displayTitle = localToolDisplayInfo(t.name, t.label).title.toLowerCase();
      return (
        t.name.toLowerCase().includes(normalizedQuery) ||
        t.label.toLowerCase().includes(normalizedQuery) ||
        displayTitle.includes(normalizedQuery) ||
        t.description.toLowerCase().includes(normalizedQuery) ||
        t.category.toLowerCase().includes(normalizedQuery)
      );
    });
  }, [liveBuiltins, builtinsEnabled, statusFilter, normalizedQuery]);

  const filteredLocalTools = useMemo(() => {
    return LOCAL_TOOLS.filter((tool) => {
      const isAllowed =
        builtinsEnabled &&
        tool.scope !== "external_only" &&
        tool.policies.some((p) => p.policy === "allowed");
      if (statusFilter === "connected" && !isAllowed) return false;
      if (statusFilter === "available" && isAllowed) return false;
      if (!normalizedQuery) return true;
      return (
        tool.label.toLowerCase().includes(normalizedQuery) ||
        tool.id.toLowerCase().includes(normalizedQuery) ||
        tool.description.toLowerCase().includes(normalizedQuery)
      );
    });
  }, [builtinsEnabled, statusFilter, normalizedQuery]);

  const filteredExternalTools = useMemo(
    () => filteredLocalTools.filter((t) => t.scope === "external_only"),
    [filteredLocalTools],
  );

  const directoryCounts = useMemo(() => {
    const localCount = hasLiveBuiltins
      ? filteredBuiltinTools.length + filteredExternalTools.length
      : filteredLocalTools.length;
    return {
      plugins: filteredServers.length + filteredComingLater.length,
      local: localCount,
    };
  }, [
    hasLiveBuiltins,
    filteredBuiltinTools.length,
    filteredExternalTools.length,
    filteredLocalTools.length,
    filteredServers.length,
    filteredComingLater.length,
  ]);

  const totalCounts = useMemo(() => {
    const externalCount = LOCAL_TOOLS.filter((t) => t.scope === "external_only").length;
    return {
      plugins: servers.length + COMING_LATER_CLOUD.length,
      local: hasLiveBuiltins ? liveBuiltins.length + externalCount : LOCAL_TOOLS.length,
    };
  }, [servers.length, hasLiveBuiltins, liveBuiltins.length]);

  const hasAnyGoogleServer = useMemo(
    () => servers.some((s) => isGoogleWorkspaceServer(s.id)),
    [servers],
  );

  return {
    ...connections,
    builtinsEnabled,
    hasLiveBuiltins,
    hasAnyGoogleServer,
    normalizedQuery,
    openCreateServerModal,
    openManageModal,
    handleSaveDraft,
    handleStartGoogleOAuth,
    handleConnectGoogle,
    handleDisconnectGoogleOAuth,
    handleSetPluginMode,
    handleToggleServerModeOrOff,
    filteredServers,
    googleServers,
    customServers,
    filteredComingLater,
    filteredBuiltinTools,
    filteredLocalTools,
    filteredExternalTools,
    directoryCounts,
    totalCounts,
  };
}

export type PluginsConnectionsModel = ReturnType<typeof usePluginsConnections>;
