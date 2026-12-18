import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { MainRouter } from "./components/shell/MainRouter";
import { Sidebar } from "./components/shell/Sidebar";
import { TopBar } from "./components/shell/TopBar";
import {
  type AgentSummary,
  type BudgetStatus,
  type MemoryEntry,
  type ProvidersStatus,
  getBudgetStatus,
  getCoreVersion,
  getPendingApprovalCount,
  getProvidersStatus,
  isTauriRuntime,
  listAgents,
  listMemories,
} from "./lib/nexus";
import type { RouteId, SettingsSection } from "./routes";

function App() {
  const [activeRoute, setActiveRoute] = useState<RouteId>("chat");
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection>("models");
  const [subBreadcrumb, setSubBreadcrumb] = useState<string | null>(null);
  const [temporaryChat, setTemporaryChat] = useState(false);
  const [quickAskDraft, setQuickAskDraft] = useState<string | null>(null);

  const [coreVersion, setCoreVersion] = useState<string | null>(null);
  const [agents, setAgents] = useState<AgentSummary[]>([]);
  const [selectedAgent, setSelectedAgent] = useState<string | null>(null);
  const [memories, setMemories] = useState<MemoryEntry[]>([]);
  const [budget, setBudget] = useState<BudgetStatus[]>([]);
  const [providersStatus, setProvidersStatus] =
    useState<ProvidersStatus | null>(null);
  const [pendingApprovals, setPendingApprovals] = useState<number>(0);

  const inTauri = isTauriRuntime();
  const initialSelectionDone = useRef(false);

  const refreshAgents = useCallback(async () => {
    if (!inTauri) return;
    try {
      const list = await listAgents();
      setAgents(list);
      if (!initialSelectionDone.current) {
        initialSelectionDone.current = true;
        const pixel = list.find((a) => a.name === "pixel-gen-style");
        if (pixel) {
          setSelectedAgent(pixel.name);
        }
      }
    } catch {
      // Ignore transient startup errors when running outside Tauri.
    }
  }, [inTauri]);

  const refreshMemories = useCallback(async () => {
    if (!inTauri) return;
    try {
      setMemories(await listMemories());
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
    if (!inTauri) return;
    void getCoreVersion().then(setCoreVersion).catch(() => {});
    void refreshAgents();
    void refreshMemories();
    void refreshTelemetry();

    let unlistenCreated: (() => void) | null = null;
    let unlistenResolved: (() => void) | null = null;
    void listen("approval:created", () => {
      void refreshApprovals();
    }).then((fn) => {
      unlistenCreated = fn;
    });
    void listen("approval:resolved", () => {
      void refreshApprovals();
    }).then((fn) => {
      unlistenResolved = fn;
    });

    const timer = window.setInterval(() => {
      void refreshTelemetry();
    }, 30_000);
    return () => {
      window.clearInterval(timer);
      unlistenCreated?.();
      unlistenResolved?.();
    };
  }, [
    inTauri,
    refreshAgents,
    refreshApprovals,
    refreshMemories,
    refreshTelemetry,
  ]);

  function handleNavigate(route: RouteId) {
    if (route !== "agents") {
      setSubBreadcrumb(null);
    }
    setActiveRoute(route);
  }

  function handleOpenSettings(section?: SettingsSection) {
    setSubBreadcrumb(null);
    if (section) {
      setSettingsSection(section);
    }
    setActiveRoute("settings");
  }

  function handleChatWithAgent(name: string) {
    setSelectedAgent(name);
    setSubBreadcrumb(null);
    setActiveRoute("chat");
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-canvas text-primary">
      {/* Layer 1: Fixed Left Sidebar */}
      <Sidebar
        activeRoute={activeRoute}
        onNavigate={handleNavigate}
        onOpenSettings={handleOpenSettings}
        version={coreVersion}
        pendingApprovals={pendingApprovals}
      />

      {/* Layer 2 & 3: Top Bar + Main Content Router */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <TopBar
          route={activeRoute}
          settingsSection={settingsSection}
          subBreadcrumb={subBreadcrumb}
          temporaryChat={temporaryChat}
          onToggleTemporaryChat={setTemporaryChat}
        />

        <MainRouter
          route={activeRoute}
          settingsSection={settingsSection}
          temporaryChat={temporaryChat}
          coreVersion={coreVersion}
          agents={agents}
          selectedAgent={selectedAgent}
          memories={memories}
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
          onWizardModeChange={setSubBreadcrumb}
          onRefreshAgents={refreshAgents}
          onRefreshMemories={refreshMemories}
          onRefreshTelemetry={refreshTelemetry}
          onRefreshApprovals={refreshApprovals}
        />
      </div>
    </div>
  );
}

export default App;
