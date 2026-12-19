import { SkeletonCards, SkeletonRows } from "../../components/ui";
import { AgentStatusCard } from "./components/AgentStatusCard";
import { KpiCards } from "./components/KpiCards";
import { NeedsYouCard } from "./components/NeedsYouCard";
import { QuickAskBar } from "./components/QuickAskBar";
import { RecentActivityFeed } from "./components/RecentActivityFeed";
import { UpNextList } from "./components/UpNextList";
import { useOverview } from "./hooks/useOverview";
import { type OverviewViewProps } from "./overview";

export function OverviewView(props: OverviewViewProps) {
  const model = useOverview(props);
  const { banner, error } = model;

  return (
    <div className="flex-1 overflow-y-auto px-6 py-6">
      <div className="mx-auto max-w-6xl space-y-6">
        {/* Date & Greeting + Quick Ask Bar (⌘K) */}
        <QuickAskBar model={model} />

        {error && (
          <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
            {error}
          </div>
        )}

        {banner && (
          <div className="rounded-xl border border-mint/30 bg-mint-bg px-4 py-3 text-xs text-mint">
            {banner}
          </div>
        )}

        {model.loading && !model.summary ? (
          <div className="space-y-4">
            <SkeletonCards count={4} />
            <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
              <div className="lg:col-span-2">
                <SkeletonRows rows={3} />
              </div>
              <SkeletonRows rows={2} />
            </div>
          </div>
        ) : (
          <>
            {/* KPI Cards */}
            <KpiCards model={model} />

            {/* Asymmetric 2-column Dashboard */}
            <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
              {/* Left Column: Up next + Recent activity */}
              <div className="space-y-4 lg:col-span-2">
                {/* Up next */}
                <UpNextList model={model} />

                {/* Recent activity */}
                <RecentActivityFeed model={model} />
              </div>

              {/* Right Column: Needs you + Agent status */}
              <div className="space-y-4">
                {/* Needs you approval card */}
                <NeedsYouCard model={model} />

                {/* Agent status card */}
                <AgentStatusCard model={model} />
              </div>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
