import { useMemo } from "react";
import { type McpServerSummary } from "../../../types";
import { listMcpTools, updateMcpServerConfig } from "../api";
import { COMING_LATER_CLOUD, LOCAL_TOOLS, buildDraft } from "../plugins";
import { useConnections } from "./useConnections";

export function usePluginsConnections() {
  const connections = useConnections();
  const {
    inTauri, setServers, servers, activeTab,
    searchQuery, setManagingServer, setDraft, draft,
    setModalTools, setLoadingTools, setToolsError, setSaving,
    setSaveMessage,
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
      const parsedArgs = draft.argsText
        .split(/\s+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const envObj: Record<string, string> = {};
      for (const row of draft.envRows) {
        const k = row.key.trim();
        if (k) envObj[k] = row.value;
      }

      const updated = await updateMcpServerConfig({
        serverId: draft.serverId,
        label: draft.label.trim() || null,
        description: draft.description.trim() || null,
        enabled: draft.enabled,
        synthetic: draft.synthetic,
        command: draft.command.trim() || null,
        args: parsedArgs,
        env: envObj,
        permissions: draft.permissions,
        defaultPermission: draft.defaultPermission,
      });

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
    openManageModal, handleSaveDraft, filteredServers, filteredComingLater,
    filteredLocalTools, tabCounts, noMatches,
  };
}

export type PluginsConnectionsModel = ReturnType<typeof usePluginsConnections>;
