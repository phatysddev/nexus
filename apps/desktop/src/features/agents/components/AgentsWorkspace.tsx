import type { AgentsModel } from "../hooks/useAgents";
import { AgentsContentHeader, agentsTabId } from "./AgentsContentHeader";
import { AgentsHeader } from "./AgentsHeader";
import { AgentSchedules } from "./AgentSchedules";
import { MyAgents } from "./MyAgents";
import { RoutingStudio } from "./RoutingStudio";
import "../workspace.css";

export function AgentsWorkspace({ model }: { model: AgentsModel }) {
  return (
    <div className="agents-workspace flex min-h-0 min-w-0 flex-1 flex-col">
      <AgentsHeader model={model} />
      <div className="min-h-0 min-w-0 flex-1 overflow-y-auto [scrollbar-gutter:stable_both-edges]">
        <div className="mx-auto w-full max-w-[1000px] px-6 pt-6 pb-12 sm:px-10">
          <AgentsContentHeader model={model} />
          {model.error && (
            <p role="alert" className="mt-4 rounded-lg border border-danger/30 bg-danger-bg px-3 py-2 text-xs wrap-anywhere text-danger">
              {model.error}
            </p>
          )}
          <div id="agents-tab-panel" role="tabpanel" aria-labelledby={agentsTabId(model.tab)} tabIndex={0}
            className="mt-6 min-w-0">
            {model.tab === "My Agents" && <MyAgents model={model} />}
            {model.tab === "Routing" && <RoutingStudio model={model} />}
            {model.tab === "Schedules" && <AgentSchedules model={model} />}
          </div>
        </div>
      </div>
    </div>
  );
}
