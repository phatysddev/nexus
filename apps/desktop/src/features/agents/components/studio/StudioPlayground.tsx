import { useState } from "react";
import { FlaskConical, Route } from "lucide-react";
import { Button, Section, StatusPill } from "../../../../components/ui";
import { redactSecrets } from "../../../../lib/redact";
import type { RoutingDecision } from "../../../../types";
import { generateAssetVariants, previewAgentRoute, runGenerativeAgent, testStudioExternal, testStudioNative } from "../../api";
import type { StudioModel } from "../../hooks/useAgentStudio";
import { studioInput } from "../../studio";
import { formatLabel } from "../AgentIdentity";
import { Field } from "./StudioFields";

interface StudioTestOutput {
  text: string;
  model?: string;
  images?: string[];
  passed?: boolean;
  details?: { label: string; passed: boolean; detail: string }[];
}

function sampleImageSize(aspect?: string | null) {
  if (aspect?.includes("2:3")) return "1024x1536";
  if (aspect?.includes("3:2")) return "1536x1024";
  return aspect?.match(/\d+x\d+/)?.[0] ?? "1024x1024";
}

export function StudioPlayground({ model }: { model: StudioModel }) {
  const [output, setOutput] = useState<StudioTestOutput | null>(null);
  const [routePrompt, setRoutePrompt] = useState("");
  const [testPrompt, setTestPrompt] = useState("");
  const [decision, setDecision] = useState<RoutingDecision>();
  const [busy, setBusy] = useState<"route" | "run" | null>(null);
  const [error, setError] = useState("");
  const project = model.projects.find((item) => item.id === model.form.projectId);
  const image = model.kind === "generative";
  const external = model.kind === "external";
  const variants = ["asset_variants", "Asset Variants"].includes(model.form.outputType ?? "");
  const liveTools = !model.localOnlyActive && model.servers.some((server) => server.enabled && !server.synthetic &&
    model.form.mcpServers?.includes(server.id));

  async function checkRoute() {
    setError("");
    setDecision(undefined);
    setBusy("route");
    try {
      setDecision(await previewAgentRoute(routePrompt.trim(), model.localOnlyActive, model.input()));
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setBusy(null);
      void model.onRefreshTelemetry?.().catch(() => {});
    }
  }

  async function testRun() {
    setError("");
    setOutput(null);
    setBusy("run");
    const f = model.form;
    try {
      if (external) {
        if (!project) throw new Error("Select a registered project to run the isolation preflight.");
        const result = await testStudioExternal(project.id, model.input());
        setOutput({ text: result.summary, passed: result.passed, details: result.checks });
      } else if (image && variants) {
        const result = await generateAssetVariants({
          prompt: [testPrompt.trim(), f.stylePrompt].filter(Boolean).join("\n\n"),
          temporary: true,
          localOnly: model.localOnlyActive,
          count: f.variantDefaults?.count,
          fidelity: f.variantDefaults?.fidelity,
          preservePalette: f.variantDefaults?.preserve_palette,
          aspectRatio: f.variantDefaults?.aspect_ratio ?? f.aspectRatio ?? undefined,
          imageModel: f.imageModel ?? undefined,
        });
        setOutput({
          text: result.statusMessage ?? `Generated ${result.variants.length} variants.`,
          model: result.model, images: result.variants.map((variant) => variant.imageDataUrl),
        });
      } else if (image) {
        const result = await runGenerativeAgent({
          prompt: testPrompt.trim(),
          temporary: true,
          localOnly: model.localOnlyActive,
          systemPrompt: f.systemPrompt,
          stylePrompt: f.stylePrompt ?? "",
          imageModel: f.imageModel ?? undefined,
          promptEnhancerModel: f.promptEnhancerModel ?? undefined,
          brain: [],
          artifactSubdir: "studio-tests",
          size: sampleImageSize(f.aspectRatio),
        });
        setOutput({
          text: result.pendingApprovals.length ? "Awaiting approval. Review the request in Approvals."
            : result.statusMessage || result.content,
          model: result.imageModel ?? result.model, images: result.imageDataUrl ? [result.imageDataUrl] : [],
        });
      } else {
        const result = await testStudioNative({
          prompt: testPrompt.trim(), systemPrompt: f.systemPrompt, model: f.model, localOnly: model.localOnlyActive,
          agent: liveTools ? model.input() : undefined,
        });
        setOutput({ text: result.awaiting_approval ? "Awaiting approval. Review the request in Approvals." : result.content, model: result.model });
      }
    } catch (reason) {
      setError(redactSecrets(String(reason)));
    } finally {
      setBusy(null);
      void model.onRefreshTelemetry?.().catch(() => {});
    }
  }

  return <div className="studio-reveal space-y-6">
    {!model.inTauri && <p className="text-xs text-muted">Live tests require the desktop runtime.</p>}
    <Section eyebrow="Auto-routing check" variant="bare">
      <p className="text-xs text-secondary">Compare this draft with general chat using its current routing metadata.</p>
      <Field label="Routing prompt"><input className={studioInput} value={routePrompt} placeholder="Ask for an action or advice…" maxLength={8000}
        onChange={(e) => setRoutePrompt(e.target.value)} /></Field>
      <Button variant="secondary" disabled={!model.inTauri || !model.valid || Boolean(busy) || !routePrompt.trim()} onClick={() => void checkRoute()}>
        <Route className="size-3.5" strokeWidth={1.75} />{busy === "route" ? "Testing route…" : "Test route"}
      </Button>
      {decision && <div className="space-y-1.5 rounded-lg border border-border-subtle bg-surface-recessed p-3 text-xs" aria-live="polite">
        <StatusPill label={decision.selectedAgentId ? `@${decision.selectedAgentId}` : "general_chat"} tone={decision.selectedAgentId ? "mint" : "neutral"} />
        {decision.userIntent && <p className="text-secondary">Intent · {formatLabel(decision.userIntent)}</p>}
        {decision.scores.map((score) => <div key={score.agent_id} className="flex items-center justify-between gap-2 font-mono text-secondary">
          <span>@{score.agent_id}</span><span>{score.score.toFixed(2)}</span>
        </div>)}
        {decision.generalChatScore != null && <div className="flex justify-between gap-2 font-mono text-secondary">
          <span>General chat</span><span>{decision.generalChatScore.toFixed(2)}</span>
        </div>}
        <p className="text-muted">{decision.reason}</p>
      </div>}
    </Section>
    <Section eyebrow="Run agent test" variant="bare">
      <p className="text-xs text-secondary">
        {external ? "Check the local adapter and selected project isolation."
          : image ? "Uses model credits. Style references stay local during this test."
          : liveTools ? "Uses live MCP tools under their configured policies. Brain documents stay local during this test."
          : "Tests the current instructions with a model."}
      </p>
      {external && !project && <p className="text-xs text-amber">Select a registered project under External Agents.</p>}
      {external && model.form.executionRuntime && model.form.executionRuntime !== "local"
        && <p className="text-xs text-muted">This preflight checks the local project and adapter.</p>}
      {image && model.localOnlyActive && <p className="text-xs text-amber">Cloud image tests are blocked in Local-only mode.</p>}
      {!external && <Field label="Test prompt">
        <textarea className={`${studioInput} resize-y`} rows={3} value={testPrompt} maxLength={8000}
          placeholder="Enter a sample request…" onChange={(e) => setTestPrompt(e.target.value)} />
      </Field>}
      <Button variant="secondary" disabled={!model.inTauri || Boolean(busy) ||
        (external ? !project : !testPrompt.trim() || liveTools && !model.valid) || (image && model.localOnlyActive)} onClick={() => void testRun()}>
        <FlaskConical className="size-3.5" strokeWidth={1.75} />{busy === "run" ? "Running test…" : external ? "Run isolation preflight" : image ? variants ? "Generate sample variants" : "Generate sample image" : "Run prompt test"}
      </Button>
      {output && <div className="space-y-2 rounded-lg border border-border-subtle bg-surface-recessed p-3 text-xs" aria-live="polite">
        {output.passed !== undefined && <StatusPill label={output.passed ? "Preflight passed" : "Preflight failed"} tone={output.passed ? "mint" : "danger"} />}
        {output.model && <p className="wrap-anywhere font-mono text-muted">{output.model}</p>}
        <p className="whitespace-pre-wrap wrap-anywhere text-secondary">{redactSecrets(output.text)}</p>
        {output.images?.map((image, index) => <img key={index} src={image} alt={`Agent test result ${index + 1}`}
          className="max-h-72 w-full rounded-md object-contain" />)}
        {output.details?.map((check) => <div key={check.label} className="border-t border-border-subtle pt-2">
          <span className={check.passed ? "text-mint" : "text-danger"}>{check.label}</span>
          <p className="mt-1 wrap-anywhere text-muted">{redactSecrets(check.detail)}</p>
        </div>)}
      </div>}
    </Section>
    {error && <p role="alert" className="rounded-lg bg-amber-bg p-3 text-xs wrap-anywhere text-amber">{error}</p>}
  </div>;
}
