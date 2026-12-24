import { useCallback, useEffect, useRef, useState } from "react";
import {
  NotificationsProvider,
  useNotifications,
} from "../components/notifications/NotificationsContext";
import { ChatSessionProvider, useChatSession } from "../features/chat/context/ChatSessionContext";
import {
  applyPreferencesToDocument,
  DEFAULT_PREFERENCES,
  watchSystemTheme,
} from "../lib/preferences";
import {
  emergencyStopAll,
  getBudgetStatus,
  getCoreVersion,
  getPendingAutonomousCount,
  getPreferences,
  getProfile,
  getProvidersStatus,
  getRuntimeStatus,
  isTauriRuntime,
  listAgents,
  listMemories,
  listProjects,
  subscribe,
} from "../lib/tauri";
import type {
  AgentSummary,
  BudgetStatus,
  MemoryEntry,
  PreferencesConfig,
  ProfileConfig,
  Project,
  ProvidersStatus,
  RuntimeStatus,
} from "../types";
import { CreateProjectOverlay } from "../features/projects/components/CreateProjectOverlay";
import { AppBootScreen, type BootPhase } from "./AppBootScreen";
import { CommandPalette } from "./CommandPalette";
import { MainRouter } from "./MainRouter";
import { studioRoute, type RouteId, type SettingsSection } from "./routes";
import { Sidebar } from "./Sidebar";

const BOOT_TIMEOUT_MS = 12_000;
const BOOT_MIN_VISIBLE_MS = 140;
const DEFAULT_PROFILE: ProfileConfig = {
  displayName: "Local User",
  workspaceSubtitle: "Personal Workspace",
  timezone: "system",
  displayCurrency: "USD",
};

interface ShellInnerProps {
  activeRoute: RouteId;
  setActiveRoute: (route: RouteId) => void;
  settingsSection: SettingsSection;
  setSettingsSection: (section: SettingsSection) => void;
  preferences: PreferencesConfig;
  setPreferences: (next: PreferencesConfig) => void;
  profile: ProfileConfig;
  setProfile: (next: ProfileConfig) => void;
  coreVersion: string | null;
  agents: AgentSummary[];
  memories: MemoryEntry[];
  projects: Project[];
  budget: BudgetStatus[];
  providersStatus: ProvidersStatus | null;
  pendingApprovals: number;
  runtimeOnline: boolean;
  showRuntimeWarningDot: boolean;
  refreshAgents: () => Promise<void>;
  refreshMemories: () => Promise<void>;
  refreshProjects: () => Promise<void>;
  refreshTelemetry: (savedProviders?: ProvidersStatus) => Promise<void>;
  refreshApprovals: () => Promise<void>;
}

function AppShellContent({
  activeRoute,
  setActiveRoute,
  settingsSection,
  setSettingsSection,
  preferences,
  setPreferences,
  profile,
  setProfile,
  coreVersion,
  agents,
  memories,
  projects,
  budget,
  providersStatus,
  pendingApprovals,
  runtimeOnline,
  showRuntimeWarningDot,
  refreshAgents,
  refreshMemories,
  refreshProjects,
  refreshTelemetry,
  refreshApprovals,
}: ShellInnerProps) {
  const {
    selectedAgent,
    setSelectedAgent,
    setAutoRoute,
    setDraftInput,
    startNewConversation,
    submitPrompt,
  } = useChatSession();
  const previousAgents = useRef(agents);
  useEffect(() => {
    const previous = previousAgents.current;
    previousAgents.current = agents;
    if (
      selectedAgent &&
      previous.some((agent) => agent.enabled && agent.name === selectedAgent) &&
      !agents.some((agent) => agent.enabled && agent.name === selectedAgent)
    ) {
      setSelectedAgent(null);
      setAutoRoute(true);
    }
  }, [agents, selectedAgent, setAutoRoute, setSelectedAgent]);
  const { openNotifications } = useNotifications();
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [activeProjectId, setActiveProjectId] = useState<string | null>(null);
  const [createProjectOpen, setCreateProjectOpen] = useState(false);
  const [lastNonSettingsRoute, setLastNonSettingsRoute] = useState<Exclude<RouteId, "settings">>(() =>
    activeRoute === "settings" ? "chat" : activeRoute,
  );
  const inTauri = isTauriRuntime();
  const isSettings = activeRoute === "settings";
  const localOnlyActive = Boolean(
    providersStatus?.privacy?.localOnlyRequests ||
      providersStatus?.privacy?.cloudModelUsage === false,
  );

  useEffect(() => {
    if (activeRoute !== "settings") {
      setLastNonSettingsRoute(activeRoute);
    }
  }, [activeRoute]);

  const handleBackToApp = useCallback(() => {
    setActiveRoute(lastNonSettingsRoute);
  }, [lastNonSettingsRoute, setActiveRoute]);

  const handleSelectProject = useCallback(
    (projectId: string) => {
      if (studioRoute()) {
        window.history.replaceState(null, "", "/");
        window.dispatchEvent(new PopStateEvent("popstate"));
      }
      setActiveProjectId(projectId);
      setActiveRoute("project");
    },
    [setActiveRoute],
  );

  const handleProjectCreated = useCallback(
    async (project: Project) => {
      setCreateProjectOpen(false);
      await refreshProjects();
      setActiveProjectId(project.id);
      setActiveRoute("project");
    },
    [refreshProjects, setActiveRoute],
  );

  const handleProjectDeleted = useCallback(
    (deletedId: string) => {
      const next = projects.find((p) => p.id !== deletedId);
      if (next) {
        setActiveProjectId(next.id);
        setActiveRoute("project");
      } else {
        setActiveProjectId(null);
        setActiveRoute("chat");
      }
    },
    [projects, setActiveRoute],
  );

  useEffect(() => {
    if (activeRoute === "project" && activeProjectId && projects.length > 0) {
      if (!projects.some((p) => p.id === activeProjectId)) {
        setActiveProjectId(projects[0].id);
      }
    }
  }, [activeProjectId, activeRoute, projects]);

  useEffect(() => {
    if (!inTauri) return;
    return subscribe("quickbar:handoff", (payload) => {
      if (payload.agent) setSelectedAgent(payload.agent);
      if (payload.prompt) setDraftInput(payload.prompt);
      if (payload.route === "approvals") {
        if (activeRoute === "settings") setActiveRoute("overview");
        openNotifications();
        return;
      }
      setActiveRoute(payload.route as RouteId);
    });
  }, [activeRoute, inTauri, openNotifications, setActiveRoute, setDraftInput, setSelectedAgent]);

  const handleOpenSettings = useCallback(
    (section?: SettingsSection) => {
      if (activeRoute !== "settings") {
        setLastNonSettingsRoute(activeRoute);
      }
      if (section) setSettingsSection(section);
      setPaletteOpen(false);
      setActiveRoute("settings");
    },
    [activeRoute, setActiveRoute, setSettingsSection],
  );

  useEffect(() => {
    const isMac =
      typeof navigator !== "undefined" &&
      /mac|iphone|ipad|ipod/i.test(navigator.platform || navigator.userAgent);

    function onKeyDown(e: KeyboardEvent) {
      if (e.defaultPrevented) return;
      if (
        document.activeElement instanceof HTMLElement &&
        document.activeElement.closest('[data-shortcut-recorder="true"]')
      ) {
        return;
      }

      const primaryMod = isMac ? e.metaKey && !e.ctrlKey : e.ctrlKey && !e.metaKey;
      if (primaryMod && !e.altKey && !e.shiftKey && e.key === ",") {
        e.preventDefault();
        handleOpenSettings();
        return;
      }

      if (!(e.metaKey || e.ctrlKey)) return;
      const key = e.key.toLowerCase();
      if (key === "k") {
        e.preventDefault();
        setPaletteOpen((prev) => !prev);
      } else if (key === "n") {
        e.preventDefault();
        startNewConversation();
        setActiveRoute("chat");
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [handleOpenSettings, setActiveRoute, startNewConversation]);

  function handleNavigate(route: RouteId) {
    if (route === "agents" && studioRoute()) {
      window.history.replaceState(null, "", "/agents");
      window.dispatchEvent(new PopStateEvent("popstate"));
    }
    setActiveRoute(route);
  }

  function handleChatWithAgent(name: string) {
    setSelectedAgent(name);
    setActiveRoute("chat");
  }

  return (
    <div className="flex h-full w-full overflow-hidden bg-canvas text-primary">
      {!isSettings && (
        <div
          id="app-sidebar"
          inert={!sidebarOpen}
          aria-hidden={!sidebarOpen}
          className={`flex shrink-0 overflow-hidden transition-[width] duration-200 ${sidebarOpen ? "w-[220px]" : "w-0"}`}
        >
          <Sidebar
            displayName={profile.displayName}
            workspaceName={profile.workspaceSubtitle}
            activeRoute={activeRoute}
            projects={projects}
            activeProjectId={activeProjectId}
            onNavigate={handleNavigate}
            onSelectProject={handleSelectProject}
            onOpenCreateProject={() => setCreateProjectOpen(true)}
            onOpenSettings={handleOpenSettings}
            version={coreVersion}
            runtimeOnline={runtimeOnline}
            showRuntimeWarningDot={showRuntimeWarningDot}
            localOnlyActive={localOnlyActive}
            sidebarOpen={sidebarOpen}
          />
        </div>
      )}

      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <MainRouter
          profile={profile}
          onProfileUpdated={setProfile}
          route={activeRoute}
          activeProjectId={activeProjectId}
          settingsSection={settingsSection}
          sidebarOpen={sidebarOpen}
          onToggleSidebar={() => setSidebarOpen((open) => !open)}
          onBackToApp={handleBackToApp}
          preferences={preferences}
          onPreferencesUpdated={(next) => {
            setPreferences(next);
            applyPreferencesToDocument(next);
          }}
          coreVersion={coreVersion}
          agents={agents}
          memories={memories}
          projects={projects}
          budget={budget}
          providersStatus={providersStatus}
          pendingApprovals={pendingApprovals}
          onOpenNotifications={openNotifications}
          onOpenCommandPalette={() => setPaletteOpen(true)}
          onQuickAskSend={(prompt) => {
            setActiveRoute("chat");
            void submitPrompt(prompt);
          }}
          onOpenQuickAsk={(prompt) => {
            if (prompt) setDraftInput(prompt);
            handleNavigate("chat");
          }}
          onNavigate={handleNavigate}
          onSelectSettingsSection={setSettingsSection}
          onChatWithAgent={handleChatWithAgent}
          onRefreshAgents={refreshAgents}
          onRefreshMemories={refreshMemories}
          onRefreshProjects={refreshProjects}
          onProjectDeleted={handleProjectDeleted}
          onRefreshTelemetry={refreshTelemetry}
          onRefreshApprovals={refreshApprovals}
        />
      </div>

      {createProjectOpen && <CreateProjectOverlay
        onClose={() => setCreateProjectOpen(false)}
        onCreated={(project) => void handleProjectCreated(project)}
      />}

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        agents={agents}
        projects={projects}
        pendingApprovals={pendingApprovals}
        onNavigate={handleNavigate}
        onSelectProject={handleSelectProject}
        onOpenCreateProject={() => setCreateProjectOpen(true)}
        onOpenNotifications={openNotifications}
        onOpenSettings={handleOpenSettings}
        onQuickAsk={(prompt, agentName) => {
          if (agentName) setSelectedAgent(agentName);
          if (prompt) setDraftInput(prompt);
          handleNavigate("chat");
        }}
        onEmergencyStop={() => {
          if (inTauri) void emergencyStopAll();
        }}
      />
    </div>
  );
}

function AppShell() {
  const inTauri = isTauriRuntime();
  const [activeRoute, setActiveRoute] = useState<RouteId>(() =>
    studioRoute() || window.location.pathname === "/agents" ? "agents" : "chat",
  );
  const [settingsSection, setSettingsSection] = useState<SettingsSection>("models");
  const [preferences, setPreferences] = useState<PreferencesConfig>(DEFAULT_PREFERENCES);
  const [profile, setProfile] = useState<ProfileConfig>(DEFAULT_PROFILE);
  const [preferencesReady, setPreferencesReady] = useState(!inTauri);
  const [coreVersion, setCoreVersion] = useState<string | null>(null);
  const [agents, setAgents] = useState<AgentSummary[]>([]);
  const [memories, setMemories] = useState<MemoryEntry[]>([]);
  const [projects, setProjects] = useState<Project[]>([]);
  const [budget, setBudget] = useState<BudgetStatus[]>([]);
  const [providersStatus, setProvidersStatus] = useState<ProvidersStatus | null>(null);
  const [pendingApprovals, setPendingApprovals] = useState<number>(0);
  const [runtimeStatus, setRuntimeStatus] = useState<RuntimeStatus | null>(null);
  const [runtimeCheckFailed, setRuntimeCheckFailed] = useState(false);
  const [bootPhase, setBootPhase] = useState<BootPhase>(inTauri ? "preferences" : "ready");
  const [bootError, setBootError] = useState<string | null>(null);
  const [bootDismissed, setBootDismissed] = useState(!inTauri);
  const [bootAttempt, setBootAttempt] = useState(0);
  const bootDoneRef = useRef(!inTauri);
  const telemetrySeqRef = useRef(0);

  const refreshRuntimeStatus = useCallback(async () => {
    if (!inTauri) return;
    try {
      setRuntimeStatus(await getRuntimeStatus());
      setRuntimeCheckFailed(false);
    } catch {
      setRuntimeCheckFailed(true);
    }
  }, [inTauri]);

  const agentRefreshId = useRef(0);
  const refreshAgents = useCallback(async () => {
    if (!inTauri) return;
    const requestId = ++agentRefreshId.current;
    const latest = await listAgents();
    if (requestId === agentRefreshId.current) setAgents(latest);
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
      setPendingApprovals(await getPendingAutonomousCount());
    } catch {
      // Handled per-view.
    }
  }, [inTauri]);

  const refreshTelemetry = useCallback(
    async (savedProviders?: ProvidersStatus, options?: { skipRuntime?: boolean }) => {
      if (!inTauri) return;
      const seq = ++telemetrySeqRef.current;
      if (savedProviders) setProvidersStatus(savedProviders);
      if (!options?.skipRuntime) {
        void refreshRuntimeStatus();
      }
      try {
        const [b, p, count] = await Promise.all([
          getBudgetStatus(),
          savedProviders ? Promise.resolve(savedProviders) : getProvidersStatus(),
          getPendingAutonomousCount(),
        ]);
        if (seq !== telemetrySeqRef.current) return;
        setBudget(b);
        setProvidersStatus(p);
        setPendingApprovals(count);
      } catch {
        // Handled per-view.
      }
    },
    [inTauri, refreshRuntimeStatus],
  );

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

  // Cold-boot sequence: runs once on initial mount (and on explicit Retry).
  useEffect(() => {
    if (!inTauri || bootDoneRef.current) return;
    let disposed = false;
    let timedOut = false;
    const startedAt = performance.now();
    setBootPhase("preferences");
    setBootError(null);

    const timeoutId = window.setTimeout(() => {
      if (disposed || bootDoneRef.current) return;
      timedOut = true;
      setRuntimeCheckFailed(true);
      setBootError("Timed out while waiting for the local NEXUS runtime.");
      setBootPhase("error");
    }, BOOT_TIMEOUT_MS);

    const prefsPromise = getPreferences();
    const runtimePromise = getRuntimeStatus();
    const versionPromise = getCoreVersion();
    const telemetryPromise = refreshTelemetry(undefined, { skipRuntime: true });
    const workspacePromise = Promise.allSettled([
      getProfile().then((saved) => { if (!disposed) setProfile(saved); }),
      refreshAgents(),
      refreshMemories(),
      refreshProjects(),
    ]);

    void (async () => {
      try {
        const prefs = await prefsPromise;
        if (!disposed) {
          setPreferences(prefs);
          applyPreferencesToDocument(prefs);
        }
      } catch {
        // Keep defaults if preferences cannot be loaded yet.
      } finally {
        if (!disposed) {
          setPreferencesReady(true);
        }
      }

      if (disposed || timedOut || bootDoneRef.current) return;
      setBootPhase("runtime");

      const [runtimeResult, versionResult] = await Promise.allSettled([
        runtimePromise,
        versionPromise,
      ]);
      if (disposed || timedOut || bootDoneRef.current) return;

      if (versionResult.status === "fulfilled") {
        setCoreVersion(versionResult.value);
      }
      if (runtimeResult.status === "fulfilled") {
        setRuntimeStatus(runtimeResult.value);
        setRuntimeCheckFailed(false);
      } else {
        window.clearTimeout(timeoutId);
        setRuntimeCheckFailed(true);
        setBootError(String(runtimeResult.reason));
        setBootPhase("error");
        return;
      }

      setBootPhase("preparing");
      await Promise.allSettled([telemetryPromise, workspacePromise]);
      window.clearTimeout(timeoutId);
      if (disposed || timedOut || bootDoneRef.current) return;

      const reduced =
        document.documentElement.dataset.reduceMotion === "true" ||
        window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
      const elapsed = performance.now() - startedAt;
      if (!reduced && elapsed < BOOT_MIN_VISIBLE_MS) {
        await new Promise((resolve) => window.setTimeout(resolve, BOOT_MIN_VISIBLE_MS - elapsed));
      }
      if (disposed || timedOut || bootDoneRef.current) return;

      bootDoneRef.current = true;
      setBootPhase("ready");
    })();

    return () => {
      disposed = true;
      window.clearTimeout(timeoutId);
    };
  }, [
    bootAttempt,
    inTauri,
    refreshAgents,
    refreshMemories,
    refreshProjects,
    refreshTelemetry,
  ]);

  // Shell-level event subscriptions & periodic telemetry refresh (mounted once).
  useEffect(() => {
    if (!inTauri) return;
    const unlistenCreated = subscribe("approval:created", (payload) => {
      if (payload.origin !== "autonomous") return;
      void refreshApprovals();
    });
    const unlistenResolved = subscribe("approval:resolved", (payload) => {
      if (payload.origin === "chat_inline") return;
      void refreshApprovals();
    });
    const unlistenRuntime = subscribe("runtime:status", () => {
      void refreshRuntimeStatus();
    });
    const timer = window.setInterval(() => {
      void refreshTelemetry();
    }, 30_000);
    return () => {
      window.clearInterval(timer);
      unlistenCreated();
      unlistenResolved();
      unlistenRuntime();
    };
  }, [inTauri, refreshApprovals, refreshRuntimeStatus, refreshTelemetry]);

  const handleBootRetry = useCallback(() => {
    bootDoneRef.current = false;
    setBootDismissed(false);
    setBootAttempt((prev) => prev + 1);
  }, []);

  const handleBootContinue = useCallback(() => {
    bootDoneRef.current = true;
    setPreferencesReady(true);
    setBootPhase("ready");
  }, []);

  const handleBootExited = useCallback(() => {
    setBootDismissed(true);
  }, []);

  const runtimeOnline = runtimeStatus ? runtimeStatus.running : Boolean(coreVersion);
  const showRuntimeWarningDot = inTauri
    ? runtimeStatus !== null
      ? !runtimeStatus.running
      : runtimeCheckFailed
    : !runtimeOnline;

  const openPrivacyFromNotifications = useCallback(() => {
    setSettingsSection("privacy");
    setActiveRoute("settings");
  }, []);

  return (
    <NotificationsProvider
      isSettings={activeRoute === "settings"}
      onApprovalSync={refreshApprovals}
      onOpenPrivacySettings={openPrivacyFromNotifications}
    >
      <ChatSessionProvider
        activeRoute={activeRoute}
        preferencesReady={preferencesReady}
        defaultTemporaryChat={preferences.defaultTemporaryChat}
        privacy={providersStatus?.privacy ?? null}
        onAfterSend={refreshTelemetry}
        onApprovalSync={refreshApprovals}
      >
        <AppShellContent
          profile={profile}
          setProfile={setProfile}
          activeRoute={activeRoute}
          setActiveRoute={setActiveRoute}
          settingsSection={settingsSection}
          setSettingsSection={setSettingsSection}
          preferences={preferences}
          setPreferences={setPreferences}
          coreVersion={coreVersion}
          agents={agents}
          memories={memories}
          projects={projects}
          budget={budget}
          providersStatus={providersStatus}
          pendingApprovals={pendingApprovals}
          runtimeOnline={runtimeOnline}
          showRuntimeWarningDot={showRuntimeWarningDot}
          refreshAgents={refreshAgents}
          refreshMemories={refreshMemories}
          refreshProjects={refreshProjects}
          refreshTelemetry={refreshTelemetry}
          refreshApprovals={refreshApprovals}
        />
        {!bootDismissed && (
          <AppBootScreen
            phase={bootPhase}
            errorDetail={bootError}
            onRetry={handleBootRetry}
            onContinue={handleBootContinue}
            onExited={handleBootExited}
          />
        )}
      </ChatSessionProvider>
    </NotificationsProvider>
  );
}

export default AppShell;
