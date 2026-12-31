import { useEffect, useState } from "react";
import { MasterDetailLayout } from "../../components/ui";
import { AboutView } from "./components/AboutView";
import { ModelsProvidersView } from "./components/ModelsProvidersView";
import { PreferencesView } from "./components/PreferencesView";
import { ProfileView } from "./components/ProfileView";
import { SettingsSidebar } from "./components/SettingsSidebar";
import { StorageView } from "./components/StorageView";
import { useSettings } from "./hooks/useSettings";
import { NotificationsView } from "./NotificationsView";
import { PluginsConnectionsView } from "./PluginsConnectionsView";
import { PrivacyPermissionsView } from "./PrivacyPermissionsView";
import { RuntimeView } from "./RuntimeView";
import { type SettingsLayoutProps } from "./settings";

const SELF_HEADER_SECTIONS = new Set([
  "models",
  "plugins",
  "runtime",
  "privacy",
  "storage",
]);

export function SettingsLayout(props: SettingsLayoutProps) {
  const model = useSettings(props);
  const {
    activeSection,
    onSelectSection,
    currentItem,
    configuringProvider,
    setConfiguringProvider,
  } = model;
  const { onBackToApp } = props;
  const [searchQuery, setSearchQuery] = useState("");

  function handleSelectSection(section: typeof activeSection) {
    setConfiguringProvider(null);
    onSelectSection(section);
  }

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented) return;
      if (configuringProvider) return;
      if (searchQuery.trim() !== "") return;
      if (
        document.querySelector('dialog[open]') ||
        document.querySelector('[role="dialog"]') ||
        document.querySelector('[data-nexus-portal="select"]')
      ) {
        return;
      }
      const active = document.activeElement;
      if (
        active instanceof HTMLElement &&
        (active.tagName === "INPUT" ||
          active.tagName === "TEXTAREA" ||
          active.tagName === "SELECT" ||
          active.isContentEditable)
      ) {
        return;
      }
      event.preventDefault();
      onBackToApp();
    }

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [configuringProvider, onBackToApp, searchQuery]);

  return (
    <MasterDetailLayout>
      <SettingsSidebar
        displayName={props.profile.displayName}
        activeSection={activeSection}
        searchQuery={searchQuery}
        onSearchChange={setSearchQuery}
        onSelectSection={handleSelectSection}
        onBackToApp={onBackToApp}
      />

      <div className="flex min-w-0 flex-1 flex-col overflow-hidden bg-canvas">
        <div data-tauri-drag-region className="h-4 shrink-0" />
        <div className="flex-1 overflow-y-auto">
          <div
            className={`mx-auto px-8 py-8 pb-12 ${
              activeSection === "plugins" ? "max-w-[860px]" : "max-w-[680px]"
            }`}
          >
            {SELF_HEADER_SECTIONS.has(activeSection) ? (
              <>
                {activeSection === "models" && <ModelsProvidersView model={model} />}
                {activeSection === "plugins" && <PluginsConnectionsView />}
                {activeSection === "runtime" && <RuntimeView />}
                {activeSection === "privacy" && (
                  <PrivacyPermissionsView model={model} />
                )}
                {activeSection === "storage" && <StorageView model={model} />}
              </>
            ) : (
              <>
                <header className="mb-8">
                  <h1 className="text-[22px] font-semibold tracking-tight text-primary">
                    {currentItem.label}
                  </h1>
                  <p className="mt-1 text-[13px] text-secondary">
                    {currentItem.description}
                  </p>
                </header>

                <div className="space-y-6">
                  {activeSection === "notifications" && <NotificationsView />}
                  {activeSection === "about" && <AboutView model={model} />}
                  {activeSection === "profile" && (
                    <ProfileView profile={props.profile} onProfileUpdated={props.onProfileUpdated} />
                  )}
                  {activeSection === "preferences" && (
                    <PreferencesView
                      preferences={props.preferences}
                      onPreferencesUpdated={props.onPreferencesUpdated}
                    />
                  )}
                </div>
              </>
            )}
          </div>
        </div>
      </div>
    </MasterDetailLayout>
  );
}
