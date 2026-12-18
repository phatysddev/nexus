import { useEffect, useState } from "react";
import { MainRouter } from "./components/shell/MainRouter";
import { Sidebar } from "./components/shell/Sidebar";
import { TopBar } from "./components/shell/TopBar";
import { getCoreVersion, isTauriRuntime } from "./lib/nexus";
import type { RouteId, SettingsSection } from "./routes";

function App() {
  const [activeRoute, setActiveRoute] = useState<RouteId>("overview");
  const [settingsSection, setSettingsSection] =
    useState<SettingsSection>("models");
  const [temporaryChat, setTemporaryChat] = useState(false);
  const [coreVersion, setCoreVersion] = useState<string | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    void getCoreVersion().then(setCoreVersion).catch(() => {});
  }, []);

  function handleOpenSettings(section?: SettingsSection) {
    if (section) {
      setSettingsSection(section);
    }
    setActiveRoute("settings");
  }

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-canvas text-primary">
      {/* Layer 1: Fixed Left Sidebar */}
      <Sidebar
        activeRoute={activeRoute}
        onNavigate={setActiveRoute}
        onOpenSettings={handleOpenSettings}
        version={coreVersion}
        pendingApprovals={0}
      />

      {/* Layer 2 & 3: Top Bar + Main Content Router */}
      <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        <TopBar
          route={activeRoute}
          settingsSection={settingsSection}
          temporaryChat={temporaryChat}
          onToggleTemporaryChat={setTemporaryChat}
        />

        <MainRouter
          route={activeRoute}
          settingsSection={settingsSection}
          temporaryChat={temporaryChat}
          coreVersion={coreVersion}
          onNavigate={setActiveRoute}
          onSelectSettingsSection={setSettingsSection}
        />
      </div>
    </div>
  );
}

export default App;
