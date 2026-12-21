import { RefreshCw } from "lucide-react";
import { SETTINGS_GROUPS } from "../../app/routes";
import { MasterDetailLayout } from "../../components/ui";
import { AboutView } from "./components/AboutView";
import { ModelsProvidersView } from "./components/ModelsProvidersView";
import { PreferencesView } from "./components/PreferencesView";
import { ProfileView } from "./components/ProfileView";
import { StorageView } from "./components/StorageView";
import { useSettings } from "./hooks/useSettings";
import { NotificationsView } from "./NotificationsView";
import { PluginsConnectionsView } from "./PluginsConnectionsView";
import { PrivacyPermissionsView } from "./PrivacyPermissionsView";
import { RuntimeView } from "./RuntimeView";
import { type SettingsLayoutProps } from "./settings";

export function SettingsLayout(props: SettingsLayoutProps) {
  const model = useSettings(props);
  const {
    activeSection, onSelectSection, onRefreshTelemetry, currentItem,
    providersStatus,
  } = model;

  return (
    <MasterDetailLayout>
      {/* Secondary Settings Sidebar */}
      <aside className="w-[210px] shrink-0 overflow-y-auto border-r border-border-subtle bg-sidebar px-3 py-5">
        <div className="space-y-5">
          {SETTINGS_GROUPS.map((group) => (
            <div key={group.label}>
              <div className="mb-1.5 px-2.5 text-[11px] font-semibold uppercase tracking-wider text-muted">
                {group.label}
              </div>
              <nav className="space-y-0.5" aria-label={group.label}>
                {group.items.map((item) => {
                  const Icon = item.icon;
                  const active = item.id === activeSection;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => onSelectSection(item.id)}
                      className={`group flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13px] transition-colors ${
                        active
                          ? "bg-mint-bg font-medium text-primary"
                          : "text-secondary hover:bg-surface-elevated hover:text-primary"
                      }`}
                    >
                      <Icon
                        className={`h-4 w-4 shrink-0 ${
                          active
                            ? "text-mint"
                            : "text-muted group-hover:text-secondary"
                        }`}
                        strokeWidth={1.75}
                      />
                      <span className="truncate">{item.label}</span>
                    </button>
                  );
                })}
              </nav>
            </div>
          ))}
        </div>
      </aside>

      {/* Scrollable Form Canvas */}
      <div className="flex-1 overflow-y-auto px-8 py-6">
        <div className="mx-auto max-w-3xl space-y-6">
          <div className="flex flex-wrap items-start justify-between gap-4 border-b border-border-subtle pb-4">
            <div>
              <h1 className="text-2xl font-semibold tracking-tight text-primary">
                {currentItem.label}
              </h1>
              <p className="mt-1 text-[13px] text-secondary">
                {currentItem.description}
              </p>
            </div>

            {activeSection === "models" && (
              <div className="flex items-center gap-2">
                <button type="button" onClick={() => onSelectSection("privacy")} className="rounded-full border border-border-subtle px-3 py-1 text-xs text-secondary hover:text-primary">{providersStatus?.privacy.localOnlyRequests || providersStatus?.privacy.cloudModelUsage === false ? "Local-only" : "Cloud + Local"}</button>
                <button
                  type="button"
                  onClick={() => void onRefreshTelemetry()}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-border-subtle bg-surface px-3 py-1.5 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
                >
                  <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
                  Refresh
                </button>

              </div>
            )}
          </div>

          {activeSection === "models" && (
            <ModelsProvidersView model={model} />
          )}

          {activeSection === "notifications" && <NotificationsView />}

          {activeSection === "plugins" && <PluginsConnectionsView />}

          {activeSection === "storage" && (
            <StorageView model={model} />
          )}

          {activeSection === "privacy" && <PrivacyPermissionsView model={model} />}

          {activeSection === "about" && (
            <AboutView model={model} />
          )}

          {activeSection === "profile" && <ProfileView />}
          {activeSection === "preferences" && (
            <PreferencesView
              preferences={props.preferences}
              onPreferencesUpdated={props.onPreferencesUpdated}
            />
          )}
          {activeSection === "runtime" && <RuntimeView />}
        </div>
      </div>
    </MasterDetailLayout>
  );
}
