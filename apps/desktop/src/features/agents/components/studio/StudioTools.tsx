import { useState } from "react";
import { Checkbox, ControlRow, Section, SegmentedControl, Switch } from "../../../../components/ui";
import type { BrainScope } from "../../../../types";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { StudioImageSettings } from "./StudioEngine";
import { StudioExternal } from "./StudioExternal";
import { StudioMcp } from "./StudioMcp";

function BrainPicker({ model }: { model: StudioModel }) {
  const docs = model.form.brain ?? [];
  const [scope, setScope] = useState<BrainScope>(() =>
    model.memories.find((doc) => docs.includes(doc.path))?.scope ?? "personal");
  const available = model.memories.filter((doc) => doc.scope === scope);
  const unavailable = docs.filter((path) => !model.memories.some((doc) => doc.path === path));

  return <div className="studio-reveal space-y-2.5 px-3 pb-3">
    <SegmentedControl ariaLabel="Memory scope" value={scope} onChange={setScope} options={[
      { value: "agents", label: "Agent" }, { value: "personal", label: "Personal" }, { value: "projects", label: "Project" },
    ]} />
    <div className="grid max-h-48 gap-2 overflow-auto">
      {available.map((doc) => <Checkbox key={doc.path} label={doc.title} description={doc.path}
        checked={docs.includes(doc.path)} onChange={(enabled) => model.patch({
          brain: enabled ? [...docs, doc.path] : docs.filter((path) => path !== doc.path),
        })} />)}
      {!available.length && <p className="text-xs text-muted">No documents in this scope.</p>}
      {unavailable.map((path) => <Checkbox key={path} label={path} description="Unavailable document"
        checked onChange={() => model.patch({ brain: docs.filter((doc) => doc !== path) })} />)}
    </div>
    {!!docs.length && <p className="text-xs text-muted">{docs.length} selected across all scopes</p>}
  </div>;
}

export function StudioTools({ model }: { model: StudioModel }) {
  return <Section eyebrow="MCP & tools" variant="bare">
    <div className="space-y-4">
      <StudioMcp model={model} />
      <StudioExternal model={model} />
      <div className="space-y-2.5 border-t border-border-subtle pt-4">
        <h4 className="text-xs font-semibold text-primary">Built-in Tools</h4>
        <div className="divide-y divide-border-subtle rounded-lg border border-border-subtle bg-surface">
          <div>
            <ControlRow label="Personal Brain (Knowledge RAG)">
              <Switch label="Personal Brain" hideLabel checked={model.brainOpen} onChange={model.toggleBrain} />
            </ControlRow>
            {model.brainOpen && <BrainPicker model={model} />}
          </div>
          <div>
            <ControlRow label="Image & Asset Generation">
              <Switch label="Image & Asset Generation" hideLabel checked={model.kind === "generative"} onChange={model.toggleImages} />
            </ControlRow>
            {model.kind === "generative" && <div className="studio-reveal space-y-3 px-3 pb-3">
              <StudioImageSettings model={model} />
            </div>}
          </div>
        </div>
        {model.engineNote && <p role="status" className="text-xs text-muted">{model.engineNote}</p>}
      </div>
    </div>
  </Section>;
}
