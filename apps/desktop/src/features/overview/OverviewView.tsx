import { SkeletonRows } from "../../components/ui";
import { AgentStatusList } from "./components/AgentStatusList";
import { MetricsStrip } from "./components/MetricsStrip";
import { NeedsYouBanner } from "./components/NeedsYouBanner";
import { OverviewNavHeader } from "./components/OverviewNavHeader";
import { QuickAskBar } from "./components/QuickAskBar";
import { RecentActivityFeed } from "./components/RecentActivityFeed";
import { UpNextList } from "./components/UpNextList";
import { useOverview } from "./hooks/useOverview";
import { type OverviewViewProps } from "./overview";

export function OverviewView(props: OverviewViewProps) {
  const model = useOverview(props);
  const { banner, error } = model;

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-canvas">
      <OverviewNavHeader model={model} />

      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[920px] space-y-8 px-6 py-8 sm:px-8">
          <QuickAskBar model={model} />

          {error && (
            <div role="alert" className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-2.5 text-xs text-danger">
              {error}
            </div>
          )}

          {banner && (
            <div role="status" className="rounded-xl border border-mint/30 bg-mint-bg px-4 py-2.5 text-xs text-mint">
              {banner}
            </div>
          )}

          {model.loading && !model.summary ? (
            <div className="space-y-6">
              <SkeletonRows rows={3} />
              <SkeletonRows rows={3} />
            </div>
          ) : (
            <>
              <MetricsStrip model={model} />
              <NeedsYouBanner model={model} />

              <div className="grid grid-cols-1 gap-10 lg:grid-cols-[minmax(0,1fr)_280px]">
                <UpNextList model={model} />
                <AgentStatusList model={model} />
              </div>

              <RecentActivityFeed model={model} />
            </>
          )}
        </div>
      </div>
    </div>
  );
}
