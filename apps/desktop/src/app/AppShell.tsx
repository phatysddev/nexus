import { useCallback, useEffect, useState } from "react";
import {
  emergencyStopAll,
  getBudgetStatus,
  getCoreVersion,
  getPendingApprovalCount,
  getPreferences,
  getProvidersStatus,
  isTauriRuntime,
  listAgents,
  listMemories,
  listProjects,
  subscribe,
} from "../lib/tauri";
import {
  applyPreferencesToDocument,
  DEFAULT_PREFERENCES,
  watchSystemTheme,
} from "../lib/preferences";
import type {
  AgentSummary,
  BudgetStatus,
  MemoryEntry,
  PreferencesConfig,
  Project,
  ProvidersStatus,
} from "../types";
import { CommandPalette } from "./CommandPalette";
import { MainRouter } from "./MainRouter";
import { studioRoute, type RouteId, type SettingsSection } from "./routes";
import { Sidebar } from "./Sidebar";
import { TopBar } from "./TopBar";

function AppShell() {
  const [activeRoute, setActiveRoute] = useState<RouteId>(() => studioRoute() || window.location.pathname === "/agents" ? "agents" : "chat");
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection>("models");
  const [temporaryChat, setTemporaryChat] = useState(false);
  const [preferences, setPreferences] = useState<PreferencesConfig>(DEFAULT_PREFERENCES);
  const [newChatNonce, setNewChatNonce] = useState(0);
  const [quickAskDraft, setQuickAskDraft] = useState<string | null>(null);

  const [coreVersion, setCoreVersion] = useState<string | null>(null);
  const [agents, setAgents] = useState<AgentSummary[]>([]);
  const [selectedAgent, setSelectedAgent] = useState<string | null>(null);
  const [memories, setMemories] = useState<MemoryEntry[]>([]);
  const [projects, setProjects] = useState<Project[]>([]);
  const [budget, setBudget] = useState<BudgetStatus[]>([]);
  const [providersStatus, setProvidersStatus] =
    useState<ProvidersStatus | null>(null);
  const [pendingApprovals, setPendingApprovals] = useState<number>(0);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(true);

  const inTauri = isTauriRuntime();
  const localOnlyActive = Boolean(
    providersStatus?.privacy?.localOnlyRequests ||
      providersStatus?.privacy?.cloudModelUsage === false,
  );

  const refreshAgents = useCallback(async () => {
    if (!inTauri) return;
    setAgents(await listAgents());
  }, [inTauri]);

  const refreshMemories = useCallback(async () => {
    if (!inTauri) return;
    try {
      setMemories(await listMemories());
    } catch {
      // Handled per-view.
    }
  }, [inTauri]);

  const refreshProjects = useCallback(async () => {
    if (!inTauri) return;
    try {
      setProjects(await listProjects());
    } catch {
      // Handled per-view.
    }
  }, [inTauri]);

  const refreshApprovals = useCallback(async () => {
    if (!inTauri) return;
    try {
      setPendingApprovals(await getPendingApprovalCount());
    } catch {
      // Handled per-view.
    }
  }, [inTauri]);

  const refreshTelemetry = useCallback(async () => {
    if (!inTauri) return;
    try {
      const [b, p, count] = await Promise.all([
        getBudgetStatus(),
        getProvidersStatus(),
        getPendingApprovalCount(),
      ]);
      setBudget(b);
      setProvidersStatus(p);
      setPendingApprovals(count);
    } catch {
      // Handled per-view.
    }
  }, [inTauri]);

  useEffect(() => {
    applyPreferencesToDocument(preferences);
    if (preferences.theme !== "system") return;
    return watchSystemTheme(() => applyPreferencesToDocument(preferences));
  }, [preferences]);

  useEffect(() => {
    if (activeRoute !== "agents" && (studioRoute() || window.location.pathname === "/agents")) {
      window.history.replaceState(null, "", "/");
    }
  }, [activeRoute]);

  useEffect(() => {
    const sync = () => {
      if (studioRoute() || window.location.pathname === "/agents") setActiveRoute("agents");
    };
    window.addEventListener("popstate", sync);
    return () => window.removeEventListener("popstate", sync);
  }, []);

  useEffect(() => {
    if (activeRoute !== "chat" && activeRoute !== "agents") setSidebarOpen(true);
  }, [activeRoute]);

  useEffect(() => {
    if (!inTauri) return;
    void getCoreVersion().then(setCoreVersion).catch(() => {});
    void getPreferences()
      .then((prefs) => {
        setPreferences(prefs);
        setTemporaryChat(prefs.defaultTemporaryChat);
        applyPreferencesToDocument(prefs);
      })
      .catch(() => {});
    void refreshAgents().catch(() => {});
    void refreshMemories();
    void refreshProjects();
    void refreshTelemetry();

    const unlistenCreated = subscribe("approval:created", refreshApprovals);
    const unlistenResolved = subscribe("approval:resolved", refreshApprovals);
    const unlistenHandoff = subscribe("quickbar:handoff", (payload) => {
      if (payload.agent) setSelectedAgent(payload.agent);
      if (payload.prompt) setQuickAskDraft(payload.prompt);
      setActiveRoute(payload.route as RouteId);
    });

    const timer = window.setInterval(() => {
      void refreshTelemetry();
    }, 30_000);
    return () => {
      window.clearInterval(timer);
      unlistenCreated();
      unlistenResolved();
      unlistenHandoff();
    };
  }, [
    inTauri,
    refreshAgents,
    refreshApprovals,
    refreshMemories,
    refreshProjects,
    refreshTelemetry,
  ]);

  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if (!(e.metaKey || e.ctrlKey)) return;
      const key = e.key.toLowerCase();
      if (key === "k") {
        e.preventDefault();
        setPaletteOpen((prev) => !prev);
      } else if (key === "n") {
        e.preventDefault();
        setNewChatNonce((n) => n + 1);
        setActiveRoute("chat");
      } else if (key === ",") {
        e.preventDefault();
        setActiveRoute("settings");
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  function handleNavigate(route: RouteId) {
    if (route === "agents" && studioRoute()) {
      window.history.replaceState(null, "", "/agents");
      window.dispatchEvent(new PopStateEvent("popstate"));
    }
    setActiveRoute(route);
  }

  function handleOpenSettings(section?: SettingsSection) {
    if (section) {
      setSettingsSection(section);
    }
    setActiveRoute("settings");
  }

  function handleChatWithAgent(name: string) {
    setSelectedAgent(name);
    setActiveRoute("chat");
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-canvas text-primary">
      {/* Layer 1: Fixed Left Sidebar */}
      <div
        id="app-sidebar"
        inert={!sidebarOpen}
        aria-hidden={!sidebarOpen}
        className={`flex shrink-0 overflow-hidden transition-[width] duration-200 ${sidebarOpen ? "w-[220px]" : "w-0"}`}
      >
      <Sidebar
        activeRoute={activeRoute}
        onNavigate={handleNavigate}
        onOpenSettings={handleOpenSettings}
        version={coreVersion}
        pendingApprovals={pendingApprovals}
      />
      </div>

      {/* Layer 2 & 3: Top Bar + Main Content Router */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {activeRoute !== "chat" && activeRoute !== "agents" && <TopBar
          route={activeRoute}
          settingsSection={settingsSection}
          temporaryChat={temporaryChat}
          localOnlyActive={localOnlyActive}
          onToggleTemporaryChat={setTemporaryChat}
        />}

        <MainRouter
          route={activeRoute}
          settingsSection={settingsSection}
          temporaryChat={temporaryChat}
          onToggleTemporaryChat={setTemporaryChat}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={() => setSidebarOpen((open) => !open)}
          preferences={preferences}
          newChatNonce={newChatNonce}
          onPreferencesUpdated={(next) => {
            setPreferences(next);
            applyPreferencesToDocument(next);
          }}
          coreVersion={coreVersion}
          agents={agents}
          selectedAgent={selectedAgent}
          memories={memories}
          projects={projects}
          budget={budget}
          providersStatus={providersStatus}
          pendingApprovals={pendingApprovals}
          quickAskDraft={quickAskDraft}
          onClearQuickAskDraft={() => setQuickAskDraft(null)}
          onOpenQuickAsk={(prompt) => {
            if (prompt) setQuickAskDraft(prompt);
            handleNavigate("chat");
          }}
          onNavigate={handleNavigate}
          onSelectSettingsSection={setSettingsSection}
          onSelectAgent={setSelectedAgent}
          onChatWithAgent={handleChatWithAgent}
          onRefreshAgents={refreshAgents}
          onRefreshMemories={refreshMemories}
          onRefreshProjects={refreshProjects}
          onRefreshTelemetry={refreshTelemetry}
          onRefreshApprovals={refreshApprovals}
        />
      </div>

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        agents={agents}
        pendingApprovals={pendingApprovals}
        onNavigate={handleNavigate}
        onOpenSettings={handleOpenSettings}
        onQuickAsk={(prompt, agentName) => {
          if (agentName) setSelectedAgent(agentName);
          if (prompt) setQuickAskDraft(prompt);
          handleNavigate("chat");
        }}
        onEmergencyStop={() => {
          if (inTauri) void emergencyStopAll();
        }}
      />
    </div>
  );
}

export default AppShell;
