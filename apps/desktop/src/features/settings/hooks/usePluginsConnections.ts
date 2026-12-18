import { useMemo } from "react";
import { type McpServerMode, type McpServerSummary } from "../../../types";
import {
  disconnectGoogleOAuth,
  listMcpTools,
  setPluginMode,
  startGoogleOAuth,
  updateMcpServerConfig,
} from "../api";
import {
  COMING_LATER_CLOUD,
  LOCAL_TOOLS,
  buildDraft,
  draftToUpdateInput,
} from "../plugins";
import { useConnections } from "./useConnections";

export function usePluginsConnections() {
  const connections = useConnections();
  const {
    inTauri, setServers, servers, setGoogleAuth, activeTab,
    searchQuery, setManagingServer, setDraft, draft,
    setModalTools, setLoadingTools, setToolsError, setSaving,
    setSaveMessage, setOauthPending, setOauthMessage,
    setSwitchingModeId, refreshServers,
  } = connections;

  async function openManageModal(server: McpServerSummary) {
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
    if (!inTauri) {
      setSaveMessage("Saving configuration requires the Tauri desktop runtime.");
      return;
    }

    setSaving(true);
    setSaveMessage(null);
    try {
      const updated = await updateMcpServerConfig(draftToUpdateInput(draft));

      setServers((prev) =>
        prev.map((s) => (s.id === updated.id ? updated : s)),
      );
      setManagingServer(updated);
      setDraft(buildDraft(updated));
      setSaveMessage("Saved to config.jsonc.");
    } catch (err) {
      setSaveMessage(`Error: ${String(err)}`);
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

  async function handleDisconnectGoogleOAuth() {
    if (!inTauri) return;
    setOauthPending(true);
    setOauthMessage(null);
    try {
      const next = await disconnectGoogleOAuth();
      setGoogleAuth(next);
      setOauthMessage("Disconnected Google Workspace account.");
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

  const normalizedQuery = searchQuery.trim().toLowerCase();

  const filteredServers = useMemo(() => {
    return servers.filter((s) => {
      const isConnected = s.status === "connected";
      if (activeTab === "connected" && !isConnected) return false;
      if (activeTab === "available" && isConnected) return false;
      if (!normalizedQuery) return true;
      const toolNames = Object.keys(s.permissions).join(" ").toLowerCase();
      return (
        s.label.toLowerCase().includes(normalizedQuery) ||
        s.id.toLowerCase().includes(normalizedQuery) ||
        s.description.toLowerCase().includes(normalizedQuery) ||
        toolNames.includes(normalizedQuery)
      );
    });
  }, [servers, activeTab, normalizedQuery]);

  const filteredComingLater = useMemo(() => {
    if (activeTab === "connected") return [];
    return COMING_LATER_CLOUD.filter((item) => {
      if (!normalizedQuery) return true;
      return (
        item.label.toLowerCase().includes(normalizedQuery) ||
        item.id.toLowerCase().includes(normalizedQuery) ||
        item.description.toLowerCase().includes(normalizedQuery)
      );
    });
  }, [activeTab, normalizedQuery]);

  const filteredLocalTools = useMemo(() => {
    if (activeTab === "available") return [];
    return LOCAL_TOOLS.filter((tool) => {
      if (!normalizedQuery) return true;
      return (
        tool.label.toLowerCase().includes(normalizedQuery) ||
        tool.id.toLowerCase().includes(normalizedQuery) ||
        tool.description.toLowerCase().includes(normalizedQuery)
      );
    });
  }, [activeTab, normalizedQuery]);

  const tabCounts = useMemo(() => {
    const connectedCloud = servers.filter((s) => s.status === "connected").length;
    const availableCloud =
      servers.filter((s) => s.status !== "connected").length +
      COMING_LATER_CLOUD.length;
    const total = servers.length + COMING_LATER_CLOUD.length + LOCAL_TOOLS.length;
    const connected = connectedCloud + LOCAL_TOOLS.length;
    return {
      all: total,
      connected,
      available: availableCloud,
    };
  }, [servers]);

  const noMatches =
    filteredServers.length === 0 &&
    filteredComingLater.length === 0 &&
    filteredLocalTools.length === 0;

  return {
    ...connections,
    openManageModal, handleSaveDraft, handleStartGoogleOAuth,
    handleDisconnectGoogleOAuth, handleSetPluginMode,
    filteredServers, filteredComingLater,
    filteredLocalTools, tabCounts, noMatches,
  };
}

export type PluginsConnectionsModel = ReturnType<typeof usePluginsConnections>;
