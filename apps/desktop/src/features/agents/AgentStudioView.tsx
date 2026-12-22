import { useState } from "react";
import { ArrowLeft, Ellipsis } from "lucide-react";
import { Button, SegmentedControl } from "../../components/ui";
import { AgentsSidebarToggle } from "./components/AgentsHeader";
import { AgentDisclosure } from "./components/AgentDisclosure";
import { AgentOverlay } from "./components/AgentOverlay";
import { ArchetypeField, Identity, PromptCapsule } from "./components/studio/StudioIdentity";
import { StudioEngine } from "./components/studio/StudioEngine";
import { StudioGovernance, StudioRouting } from "./components/studio/StudioGovernance";
import { StudioPlayground, type StudioTestOutput } from "./components/studio/StudioPlayground";
import { StudioPreview } from "./components/studio/StudioPreview";
import { useAgentStudio, type AgentStudioProps } from "./hooks/useAgentStudio";
import { starterTemplates } from "./templates";
import "./studio.css";
import "./workspace.css";

type StudioTab = "preview" | "test";
const tabs = [{ value: "preview", label: "Preview" }, { value: "test", label: "Test" }] as const;

export function AgentStudioView(props: AgentStudioProps) {
  const model = useAgentStudio(props);
  const [tab, setTab] = useState<StudioTab>("preview");
  const [templateMenu, setTemplateMenu] = useState(false);
  const [revision, setRevision] = useState(0);
  const [testOutput, setTestOutput] = useState<{ form: typeof model.form; output: StudioTestOutput }>();
  const locked = Boolean(model.busy);
  const canSave = model.valid && model.inTauri && !locked;
  const output = testOutput?.form === model.form ? testOutput.output : null;
  const title = model.form.displayName?.trim() || "New agent";

  function viewMarkdown() {
    setTab("preview");
    setRevision((value) => value + 1);
    window.requestAnimationFrame(() => document.getElementById("studio-markdown")?.scrollIntoView({ block: "nearest" }));
  }

  return <div className="agent-studio flex min-h-0 min-w-0 flex-1 flex-col">
    <header className="studio-header relative z-20 flex h-[48px] shrink-0 items-center gap-2 border-b border-border-subtle bg-canvas px-3 sm:px-4">
      <AgentsSidebarToggle model={model} />
      <a href="/agents" className="inline-flex shrink-0 items-center gap-1 rounded-lg text-xs text-secondary hover:text-primary"
        onClick={(e) => { e.preventDefault(); props.onClose(); }}>
        <ArrowLeft className="size-3.5" strokeWidth={1.75} /> Agents
      </a>
      <span className="studio-header-slash shrink-0 px-1 text-xs text-muted">/</span>
      <h1 className="studio-header-name min-w-0 truncate text-[13px] font-semibold text-primary" title={title}>{title}</h1>
      {(model.dirty || (props.agent && !props.agent.enabled)) && <span className="studio-header-dirty inline-flex shrink-0 items-center gap-1.5 pl-1 text-[11px] text-muted">
        <span className="size-1.5 rounded-full bg-amber" />{model.dirty && props.agent ? "Unsaved" : "Draft"}
      </span>}
      <div className="ml-auto flex shrink-0 items-center gap-1.5">
        {!props.agent?.enabled && <Button variant="compact" disabled={!canSave} onClick={() => void model.save(false)}>Save draft</Button>}
        <Button variant="primarySmall" disabled={!canSave} onClick={() => void model.save(props.agent?.enabled ?? true)}>
          {model.busy === "save" ? "Saving…" : props.agent ? "Save changes" : "Activate agent"}
        </Button>
        <AgentDisclosure label="Agent studio options" trigger={<Ellipsis className="size-4" strokeWidth={1.75} />} className="w-48 p-1 text-xs">
          {(close) => <>
            <button className="studio-menu-item" type="button" disabled={locked} onClick={() => { close(); setTemplateMenu(true); }}>Load starter template</button>
            <button className="studio-menu-item" type="button" disabled={locked} onClick={() => { close(); model.reset(); }}>Reset form</button>
            <button className="studio-menu-item" type="button" onClick={() => { close(); viewMarkdown(); }}>View Markdown preview</button>
          </>}
        </AgentDisclosure>
      </div>
    </header>
    <div className="studio-split">
      <div className="studio-builder min-w-0">
        <div className="mx-auto max-w-[740px] space-y-6 px-6 py-6 sm:px-8">
          {!model.inTauri && <p className="text-xs text-muted">Connect the desktop runtime to generate drafts, test, or save.</p>}
          {model.error && <p role="alert" className="rounded-lg border border-danger/25 bg-danger-bg px-3 py-2 text-xs wrap-anywhere text-danger">{model.error}</p>}
          <PromptCapsule model={model} />
          <fieldset disabled={locked} className="min-w-0 space-y-6">
            <ArchetypeField model={model} />
            <Identity model={model} />
            <StudioEngine model={model} />
            <StudioRouting model={model} />
            <StudioGovernance model={model} />
          </fieldset>
        </div>
      </div>
      <aside className="studio-inspector min-w-0" aria-label="Studio panel">
        <div className="studio-tabbar sticky top-0 z-10 px-4 pt-4 pb-3 sm:px-5">
          <SegmentedControl ariaLabel="Studio panel" value={tab} onChange={setTab} options={[...tabs]} />
        </div>
        <div className="px-4 pb-6 sm:px-5">
          <div hidden={tab !== "preview"}>
            <StudioPreview model={model} output={output} markdown={revision > 0} revision={revision} />
          </div>
          <div hidden={tab !== "test"}>
            <StudioPlayground key={model.kind} model={model} output={output}
              onOutput={(next) => setTestOutput(next ? { form: model.form, output: next } : undefined)} />
          </div>
        </div>
      </aside>
    </div>
    {templateMenu && <AgentOverlay variant="preview" label="Load starter template" onClose={() => setTemplateMenu(false)}>
      <div className="space-y-3 p-5">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-sm font-semibold text-primary">Load starter template</h2>
          <Button variant="compact" onClick={() => setTemplateMenu(false)}>Cancel</Button>
        </div>
        <div className="grid gap-2">
          {starterTemplates.map((template) => <button key={template.id} type="button"
            className="rounded-lg border border-border-subtle p-3 text-left transition-colors hover:bg-surface-elevated"
            onClick={() => { model.loadTemplate(template); setTemplateMenu(false); }}>
            <span className="block text-xs font-semibold text-primary">{template.name}</span>
            <span className="mt-1 block text-xs text-secondary">{template.description}</span>
          </button>)}
        </div>
      </div>
    </AgentOverlay>}
  </div>;
}
