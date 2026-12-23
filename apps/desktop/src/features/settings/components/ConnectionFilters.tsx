import { SearchInput, UnderlineTabs } from "../../../components/ui";
import { type PluginsConnectionsModel } from "../hooks/usePluginsConnections";
import { type PluginTab } from "../plugins";

export function ConnectionFilters({ model }: { model: PluginsConnectionsModel }) {
  const { activeTab, setActiveTab, searchQuery, setSearchQuery, tabCounts } = model;

  const tabs: readonly { id: PluginTab; label: string; count: number }[] = [
    { id: "all", label: "All", count: tabCounts.all },
    { id: "connected", label: "Connected", count: tabCounts.connected },
    { id: "available", label: "Available", count: tabCounts.available },
  ];

  return (
    <div className="mb-6 flex flex-wrap items-center justify-between gap-4 border-b border-border-subtle pb-2.5">
      <UnderlineTabs
        label="Plugin filters"
        tabs={tabs}
        value={activeTab}
        onChange={setActiveTab}
        tabId={(id) => `plugins-tab-${id}`}
      />
      <SearchInput
        label="Search plugins or tools"
        value={searchQuery}
        onChange={setSearchQuery}
        widthClassName="w-40 focus-within:w-56 sm:w-44 sm:focus-within:w-64"
        blurOnEscape
      />
    </div>
  );
}
