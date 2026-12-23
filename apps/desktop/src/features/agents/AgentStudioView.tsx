import { useState } from "react";
import { ArrowLeft, LayoutTemplate, Play } from "lucide-react";
import { Button, Section } from "../../components/ui";
import { NotificationBell } from "../../components/notifications/NotificationBell";
import { AgentOverlay } from "./components/AgentOverlay";
import { AgentIcon } from "./components/AgentIcon";
import { Identity, PromptCapsule } from "./components/studio/StudioIdentity";
import { StudioModelFields } from "./components/studio/StudioEngine";
import { StudioGovernance, StudioRouting } from "./components/studio/StudioGovernance";
import { StudioPlayground } from "./components/studio/StudioPlayground";
import { StudioPreview } from "./components/studio/StudioPreview";
import { StudioTools } from "./components/studio/StudioTools";
import { useAgentStudio, type AgentStudioProps } from "./hooks/useAgentStudio";
import { starterTemplates } from "./templates";
import "./studio.css";
import "./workspace.css";

export function AgentStudioView(props: AgentStudioProps) {
  const model = useAgentStudio(props);
  const [dialog, setDialog] = useState<"templates" | "test" | null>(null);
  const locked = Boolean(model.busy);
  const canSave = model.valid && model.inTauri && !locked;
  const title = props.agent ? model.form.displayName?.trim() || "Edit agent" : "New agent";

  return <div className="agent-studio flex min-h-0 min-w-0 flex-1 flex-col bg-canvas">
    <header className="flex h-[48px] shrink-0 items-center justify-between border-b border-border-subtle px-4">
      <Button variant="ghost" onClick={props.onClose}>
        <ArrowLeft className="size-4" strokeWidth={1.75} /> Back
      </Button>
      <NotificationBell />
    </header>
    <div className="studio-builder min-h-0 flex-1 overflow-y-auto">
      <div className="mx-auto max-w-[780px] space-y-6 px-6 pt-7 pb-28 sm:px-8">
        <Section variant="bare">
          <h1 className="wrap-anywhere text-2xl font-semibold tracking-tight text-primary">{title}</h1>
          {model.form.name && <p className="wrap-anywhere font-mono text-xs text-muted">@{model.form.name}</p>}
          <PromptCapsule model={model} templateAction={
            <Button variant="secondary" disabled={locked} onClick={() => setDialog("templates")}>
              <LayoutTemplate className="size-4" strokeWidth={1.75} /> Templates
            </Button>
          } />
        </Section>
        {!model.inTauri && <p className="text-xs text-muted">Generating, testing and saving require the desktop runtime.</p>}
        <fieldset disabled={locked} className="min-w-0 space-y-6">
          <Identity model={model} />
          <StudioModelFields model={model} />
          <StudioTools model={model} />
          <StudioRouting model={model} />
          <StudioGovernance model={model} />
        </fieldset>
      </div>
    </div>
    <footer className="studio-actions z-10 shrink-0 border-t border-border-subtle backdrop-blur">
      <div className="mx-auto max-w-[780px] space-y-2 px-6 py-2.5 sm:px-8">
        {model.error && <p role="alert" className="wrap-anywhere rounded-lg bg-danger-bg px-3 py-2 text-xs text-danger">{model.error}</p>}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <Button variant="ghost" disabled={locked} onClick={() => setDialog("test")}>
            <Play className="size-4" strokeWidth={1.75} /> Test
          </Button>
          <div className="ml-auto flex flex-wrap justify-end gap-2">
            <Button variant="secondary" disabled={!canSave} onClick={() => void model.save(false)}>Save draft</Button>
            <Button variant="primary" disabled={!canSave} onClick={() => void model.save(true)}>
              {model.busy === "save" ? "Saving…" : props.agent ? "Save changes" : "Create agent"}
            </Button>
          </div>
        </div>
      </div>
    </footer>
    {dialog && <AgentOverlay variant="preview" label={dialog === "templates" ? "Starter templates" : "Test & preview"}
      onClose={() => setDialog(null)}>
      <div className="agents-overlay-panel studio-dialog studio-reveal w-full max-w-[580px] space-y-5 overflow-auto rounded-xl border border-border-subtle p-5">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-base font-semibold text-primary">{dialog === "templates" ? "Starter templates" : "Test & preview"}</h2>
          <Button variant="ghost" onClick={() => setDialog(null)}>Close</Button>
        </div>
        {dialog === "templates" ? <div className="grid gap-2">
          {starterTemplates.map((template) => <button key={template.id} type="button"
            className="studio-tile flex items-start gap-3 p-3 text-left"
            onClick={() => { model.loadTemplate(template); setDialog(null); }}>
            <AgentIcon archetype={template.archetype} icon={template.icon} compact />
            <span>
              <span className="block text-xs font-semibold text-primary">{template.name}</span>
              <span className="mt-1 block text-xs text-secondary">{template.description}</span>
            </span>
          </button>)}
        </div> : <>
          <StudioPreview model={model} />
          <StudioPlayground model={model} />
        </>}
      </div>
    </AgentOverlay>}
  </div>;
}
