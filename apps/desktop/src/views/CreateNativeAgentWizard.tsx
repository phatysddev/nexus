import { useEffect, useMemo, useState } from "react";
import {
  Bot,
  CheckCircle2,
  Mail,
  Play,
  ShieldCheck,
  Sparkles,
  XCircle,
} from "lucide-react";
import {
  type AgentSummary,
  type AutonomyLevel,
  type McpServerSummary,
  type MemoryEntry,
  type NativeSyntheticTestResult,
  type ToolPermission,
  isTauriRuntime,
  listMcpServers,
  saveAgent,
  testNativeAgent,
} from "../lib/nexus";
import {
  type ActionPolicy,
  PolicyBadge,
  StatusPill,
  ToggleSwitch,
  WizardStepper,
} from "../components/ui";

interface CreateNativeAgentWizardProps {
  initialAgent?: AgentSummary | null;
  memories: MemoryEntry[];
  onCancel: () => void;
  onSaved: (agent: AgentSummary) => Promise<void>;
}

const WIZARD_STEPS = [
  { id: "identity", label: "Identity" },
  { id: "configuration", label: "Configuration" },
  { id: "tools", label: "Tools & Trust" },
  { id: "test", label: "Test & Activate" },
];

const DEFAULT_SYSTEM_PROMPT = `You are **My Subscription**, a personal finance and subscription-tracking assistant in NEXUS.

Follow this Smart Routing & Governed Autonomy workflow:
1. Search authorized Gmail receipts (gmail__search_messages / gmail__read_message, read-only allow) to collect recent recurring subscription invoices.
2. Convert foreign-currency charges (e.g., USD at ~35.00 THB/USD) into **THB** when summarizing monthly spend, and clearly flag any estimated conversions or missing invoices.
3. Present a clean Markdown table followed by the total monthly and annualized spend in THB.
4. Never send emails or write to Google Sheets without explicit user approval.`;

const DEFAULT_TOOL_PERMISSIONS: Record<string, ToolPermission> = {
  "gmail:search_messages": "allow",
  "gmail:read_message": "allow",
  "gmail:create_draft": "ask",
  "gmail:send_email": "deny",
  "gmail:delete_email": "deny",
  "google-sheets:append_rows": "ask",
  "google-sheets:update_sheet": "ask",
};

const FALLBACK_SERVERS: McpServerSummary[] = [
  {
    id: "gmail",
    label: "Gmail",
    description: "Search and read receipt emails for subscription summaries.",
    enabled: true,
    synthetic: true,
    command: null,
    args: [],
    env: {},
    permissions: {
      search_messages: "allow",
      read_message: "allow",
      create_draft: "ask",
      send_email: "deny",
      delete_email: "deny",
    },
    defaultPermission: "ask",
    status: "connected",
    permissionSummary: { allow: 2, ask: 1, deny: 2 },
  },
  {
    id: "google-sheets",
    label: "Google Sheets",
    description: "Append structured rows and update spreadsheets.",
    enabled: true,
    synthetic: true,
    command: null,
    args: [],
    env: {},
    permissions: {
      append_rows: "ask",
      update_sheet: "ask",
    },
    defaultPermission: "ask",
    status: "connected",
    permissionSummary: { allow: 0, ask: 2, deny: 0 },
  },
];

function permissionToPolicy(p: ToolPermission): ActionPolicy {
  if (p === "allow") return "allowed";
  if (p === "deny") return "denied";
  return "ask";
}

export function CreateNativeAgentWizard({
  initialAgent,
  memories,
  onCancel,
  onSaved,
}: CreateNativeAgentWizardProps) {
  const isEditing = Boolean(initialAgent);
  const inTauri = isTauriRuntime();
  const [step, setStep] = useState(0);

  // Step 1: Identity
  const [name, setName] = useState(initialAgent?.name ?? "my-subscription");
  const [category, setCategory] = useState(
    initialAgent?.category ?? "Personal Finance",
  );
  const [description, setDescription] = useState(
    initialAgent?.description ??
      "Tracks recurring online subscriptions from authorized Gmail receipts and summarizes monthly spend in THB.",
  );
  const [capabilities, setCapabilities] = useState(
    initialAgent?.capabilities.length
      ? initialAgent.capabilities.join(", ")
      : "subscription-audit, receipt-filtering, thb-conversion",
  );
  const [routingExample, setRoutingExample] = useState(
    initialAgent?.routingExamples[0] ??
      "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?",
  );

  // Step 2: Configuration
  const [provider, setProvider] = useState(initialAgent?.provider ?? "openai");
  const [primaryModel, setPrimaryModel] = useState(
    initialAgent?.model ?? "openai/gpt-6.1-terra",
  );
  const [triageModel, setTriageModel] = useState(
    initialAgent?.triageModel ?? "openai/gpt-6-luna",
  );
  const [temperature, setTemperature] = useState(
    initialAgent?.temperature ?? 0.2,
  );
  const [systemPrompt, setSystemPrompt] = useState(
    initialAgent?.systemPrompt || DEFAULT_SYSTEM_PROMPT,
  );
  const [preferredCurrency, setPreferredCurrency] = useState(
    initialAgent?.preferredCurrency ?? "THB",
  );
  const [outputFormat, setOutputFormat] = useState(
    initialAgent?.outputFormat ?? "Structured summary",
  );
  const [includeSourceRefs, setIncludeSourceRefs] = useState(
    initialAgent?.includeSourceReferences ?? true,
  );
  const [reportUncertainty, setReportUncertainty] = useState(
    initialAgent?.reportUncertainty ?? true,
  );

  // Step 3: Tools & Trust
  const [autonomy, setAutonomy] = useState<AutonomyLevel>(
    initialAgent?.autonomy ?? "adaptive",
  );
  const [availableServers, setAvailableServers] = useState<McpServerSummary[]>(
    inTauri ? [] : FALLBACK_SERVERS,
  );
  const [selectedMcpServers, setSelectedMcpServers] = useState<string[]>(
    initialAgent?.mcpServers.length
      ? initialAgent.mcpServers
      : ["gmail", "google-sheets"],
  );
  const [toolPermissions, setToolPermissions] = useState<
    Record<string, ToolPermission>
  >(() =>
    initialAgent && Object.keys(initialAgent.toolPermissions).length > 0
      ? { ...initialAgent.toolPermissions }
      : { ...DEFAULT_TOOL_PERMISSIONS },
  );
  const [selectedBrain, setSelectedBrain] = useState<string[]>(
    initialAgent?.brain.length ? initialAgent.brain : ["profile.md"],
  );
  const [maxToolCalls, setMaxToolCalls] = useState(
    String(initialAgent?.maxToolCalls ?? 8),
  );
  const [maxDurationMins, setMaxDurationMins] = useState(
    String(initialAgent?.maxDurationMins ?? 5),
  );
  const [executionBudgetUsd, setExecutionBudgetUsd] = useState(
    String(initialAgent?.executionBudgetUsd ?? 0.25),
  );

  // Step 4: Test & Activate
  const [testPrompt, setTestPrompt] = useState(
    initialAgent?.routingExamples[0] ??
      "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?",
  );
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] =
    useState<NativeSyntheticTestResult | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!inTauri) return;
    void listMcpServers()
      .then((list) => {
        setAvailableServers(list.length > 0 ? list : FALLBACK_SERVERS);
      })
      .catch(() => {
        setAvailableServers(FALLBACK_SERVERS);
      });
  }, [inTauri]);

  const slugValid = /^[a-z0-9-]+$/.test(name.trim()) && name.trim().length > 0;
  const canContinue =
    step === 0
      ? slugValid && description.trim().length > 0
      : step === 1
        ? primaryModel.trim().length > 0 && systemPrompt.trim().length > 0
        : true;

  const permissionSummaryCounts = useMemo(() => {
    let allow = 0;
    let ask = 0;
    let deny = 0;
    for (const [key, perm] of Object.entries(toolPermissions)) {
      const serverId = key.split(":")[0];
      if (!selectedMcpServers.includes(serverId)) continue;
      if (perm === "allow") allow += 1;
      else if (perm === "ask") ask += 1;
      else deny += 1;
    }
    return { allow, ask, deny };
  }, [toolPermissions, selectedMcpServers]);

  function handleProviderChange(nextProvider: string) {
    setProvider(nextProvider);
    if (nextProvider === "gemini") {
      if (primaryModel.startsWith("openai/")) {
        setPrimaryModel("gemini/gemini-3.8-flash");
      }
      if (triageModel.startsWith("openai/")) {
        setTriageModel("gemini/gemini-2.5-flash-lite");
      }
    } else if (nextProvider === "openai") {
      if (primaryModel.startsWith("gemini/")) {
        setPrimaryModel("openai/gpt-6.1-terra");
      }
      if (triageModel.startsWith("gemini/")) {
        setTriageModel("openai/gpt-6-luna");
      }
    }
  }

  function toggleServer(serverId: string) {
    setSelectedMcpServers((prev) =>
      prev.includes(serverId)
        ? prev.filter((id) => id !== serverId)
        : [...prev, serverId],
    );
    setTestResult(null);
  }

  function toggleBrain(path: string) {
    setSelectedBrain((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path],
    );
  }

  function setToolPolicy(scopedKey: string, perm: ToolPermission) {
    setToolPermissions((prev) => ({ ...prev, [scopedKey]: perm }));
    setTestResult(null);
  }

  async function handleRunSyntheticTest() {
    setError(null);
    setTesting(true);
    try {
      const parsedMaxCalls = Number.parseInt(maxToolCalls, 10) || 8;
      const parsedBudget = Number.parseFloat(executionBudgetUsd) || 0.25;

      if (!inTauri) {
        const hasGmail = selectedMcpServers.includes("gmail");
        setTestResult({
          passed: hasGmail,
          currency: preferredCurrency || "THB",
          totalMonthlyThb: hasGmail ? 1536 : 0,
          statusMessage: hasGmail
            ? `${name} ready · Analyzed 5 authorized synthetic Gmail receipts`
            : "Enable gmail MCP server to run receipt test",
          previewMarkdown: hasGmail
            ? "Netflix 419 THB · Spotify 139 THB · ChatGPT Plus 700 THB · iCloud+ 99 THB · YouTube Premium 179 THB — Total: 1,536.00 THB/mo"
            : "Gmail MCP server is disabled.",
          checks: [
            {
              label: "Read-only receipt scan (gmail:search_messages)",
              passed: hasGmail,
              detail: hasGmail
                ? "Allowed · retrieved 5 synthetic receipts"
                : "Gmail not selected",
            },
          ],
          citations: hasGmail
            ? [{ label: "Gmail receipts", count: 5, serverId: "gmail" }]
            : [],
          toolCalls: [],
        });
        return;
      }

      const res = await testNativeAgent({
        agentName: name.trim() || "native-agent",
        prompt: testPrompt.trim() || "ฉันจ่ายค่าบริการออนไลน์เดือนละเท่าไหร่?",
        preferredCurrency: preferredCurrency || "THB",
        mcpServers: selectedMcpServers,
        toolPermissions,
        maxToolCalls: parsedMaxCalls,
        executionBudgetUsd: parsedBudget,
      });
      setTestResult(res);
    } catch (e) {
      setError(String(e));
    } finally {
      setTesting(false);
    }
  }

  async function persistAgent(enabled: boolean) {
    if (!inTauri) {
      setError("Saving agents requires the Tauri desktop runtime.");
      return;
    }
    if (!slugValid) {
      setError(
        "Agent name must use lowercase letters, digits, and hyphens only.",
      );
      return;
    }

    setError(null);
    setSaving(true);
    try {
      const saved = await saveAgent({
        name: name.trim(),
        description: description.trim(),
        archetype: "native",
        provider,
        tier: "primary",
        model: primaryModel.trim(),
        triageModel: triageModel.trim() || null,
        temperature,
        enabled,
        brain: selectedBrain,
        systemPrompt: systemPrompt.trim(),
        category: category.trim() || null,
        capabilities: capabilities
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        routingExamples: routingExample.trim() ? [routingExample.trim()] : [],
        outputFormat: outputFormat.trim() || "Structured summary",
        preferredCurrency: preferredCurrency.trim() || "THB",
        includeSourceReferences: includeSourceRefs,
        reportUncertainty,
        autonomy,
        maxToolCalls: Number.parseInt(maxToolCalls, 10) || 8,
        maxDurationMins: Number.parseInt(maxDurationMins, 10) || 5,
        executionBudgetUsd: Number.parseFloat(executionBudgetUsd) || 0.25,
        mcpServers: selectedMcpServers,
        toolPermissions,
      });
      await onSaved(saved);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col bg-canvas">
      {/* Top Stepper */}
      <div className="border-b border-border-subtle bg-sidebar px-6 py-3.5">
        <div className="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg border border-mint/40 bg-mint-bg text-mint">
              <Bot className="h-4 w-4" strokeWidth={1.75} />
            </div>
            <div>
              <h1 className="text-sm font-semibold text-primary">
                {isEditing ? `Edit @${initialAgent?.name}` : "Create Native Agent"}
              </h1>
              <p className="text-[11px] text-muted">
                Smart Routing + Governed MCP Tool Execution
              </p>
            </div>
          </div>

          <WizardStepper steps={WIZARD_STEPS} currentStep={step} />
        </div>
      </div>

      {/* Main Content + Sticky Preview */}
      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div className="flex-1 overflow-y-auto px-6 py-6">
          <div className="mx-auto max-w-2xl space-y-5">
            {error && (
              <div className="rounded-xl border border-danger/30 bg-danger-bg px-4 py-3 text-xs text-danger">
                {error}
              </div>
            )}

            {step === 0 && (
              <div className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
                <div>
                  <h2 className="text-base font-semibold text-primary">
                    1. Agent Identity
                  </h2>
                  <p className="mt-0.5 text-xs text-secondary">
                    Stored as{" "}
                    <code className="font-mono text-primary">
                      ~/.config/nexus/agents/{name || "agent"}.md
                    </code>
                  </p>
                </div>

                <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Agent ID (filename slug)
                    </label>
                    <input
                      type="text"
                      value={name}
                      disabled={isEditing}
                      onChange={(e) => setName(e.target.value)}
                      placeholder="my-subscription"
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-[13px] text-primary focus:border-border-strong focus:outline-none disabled:opacity-60"
                    />
                    {!slugValid && (
                      <p className="mt-1 text-[11px] text-danger">
                        Use lowercase letters, digits, and hyphens only.
                      </p>
                    )}
                  </div>

                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Category
                    </label>
                    <input
                      type="text"
                      value={category}
                      onChange={(e) => setCategory(e.target.value)}
                      placeholder="Personal Finance"
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
                    />
                  </div>
                </div>

                <div>
                  <label className="block text-xs font-medium text-secondary">
                    Description
                  </label>
                  <textarea
                    rows={2}
                    value={description}
                    onChange={(e) => setDescription(e.target.value)}
                    className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
                  />
                </div>

                <div>
                  <label className="block text-xs font-medium text-secondary">
                    Capabilities (comma-separated)
                  </label>
                  <input
                    type="text"
                    value={capabilities}
                    onChange={(e) => setCapabilities(e.target.value)}
                    className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
                  />
                </div>

                <div>
                  <label className="block text-xs font-medium text-secondary">
                    Routing Example Prompt
                  </label>
                  <input
                    type="text"
                    value={routingExample}
                    onChange={(e) => {
                      setRoutingExample(e.target.value);
                      setTestPrompt(e.target.value);
                    }}
                    className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
                  />
                </div>
              </div>
            )}

            {step === 1 && (
              <div className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
                <div>
                  <h2 className="text-base font-semibold text-primary">
                    2. Model &amp; Response Configuration
                  </h2>
                  <p className="mt-0.5 text-xs text-secondary">
                    Uses Smart Routing: a low-cost triage model filters receipts,
                    and your primary model synthesizes structured summaries.
                  </p>
                </div>

                <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Provider
                    </label>
                    <select
                      value={provider}
                      onChange={(e) => handleProviderChange(e.target.value)}
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
                    >
                      <option value="openai">OpenAI</option>
                      <option value="gemini">Google Gemini</option>
                    </select>
                  </div>

                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Primary Synthesis Model
                    </label>
                    <input
                      type="text"
                      value={primaryModel}
                      onChange={(e) => setPrimaryModel(e.target.value)}
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
                    />
                  </div>

                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Triage Filter Model
                    </label>
                    <input
                      type="text"
                      value={triageModel}
                      onChange={(e) => setTriageModel(e.target.value)}
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
                    />
                  </div>
                </div>

                <div>
                  <div className="flex items-center justify-between text-xs">
                    <label className="font-medium text-secondary">
                      Temperature
                    </label>
                    <span className="font-mono text-mint">
                      {temperature.toFixed(2)}
                    </span>
                  </div>
                  <input
                    type="range"
                    min="0"
                    max="1"
                    step="0.05"
                    value={temperature}
                    onChange={(e) =>
                      setTemperature(Number.parseFloat(e.target.value))
                    }
                    className="mt-2 w-full accent-emerald-400"
                  />
                </div>

                <div>
                  <label className="block text-xs font-medium text-secondary">
                    System Prompt
                  </label>
                  <textarea
                    rows={6}
                    value={systemPrompt}
                    onChange={(e) => setSystemPrompt(e.target.value)}
                    className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs leading-relaxed text-primary focus:border-border-strong focus:outline-none"
                  />
                </div>

                <div className="grid grid-cols-1 gap-4 border-t border-border-subtle pt-4 sm:grid-cols-2">
                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Preferred Currency
                    </label>
                    <select
                      value={preferredCurrency}
                      onChange={(e) => setPreferredCurrency(e.target.value)}
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
                    >
                      <option value="THB">THB (Thai Baht)</option>
                      <option value="USD">USD (US Dollar)</option>
                      <option value="EUR">EUR (Euro)</option>
                    </select>
                  </div>

                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Output Format
                    </label>
                    <select
                      value={outputFormat}
                      onChange={(e) => setOutputFormat(e.target.value)}
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
                    >
                      <option value="Structured summary">
                        Structured summary
                      </option>
                      <option value="Executive brief">Executive brief</option>
                      <option value="JSON report">JSON report</option>
                    </select>
                  </div>
                </div>

                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
                    <span className="text-xs text-primary">
                      Include source references
                    </span>
                    <ToggleSwitch
                      checked={includeSourceRefs}
                      onChange={setIncludeSourceRefs}
                    />
                  </div>
                  <div className="flex items-center justify-between rounded-lg border border-border-subtle bg-canvas px-3.5 py-2.5">
                    <span className="text-xs text-primary">
                      Report uncertainty
                    </span>
                    <ToggleSwitch
                      checked={reportUncertainty}
                      onChange={setReportUncertainty}
                    />
                  </div>
                </div>
              </div>
            )}

            {step === 2 && (
              <div className="space-y-5 rounded-xl border border-border-subtle bg-surface p-5">
                <div>
                  <h2 className="text-base font-semibold text-primary">
                    3. Tools, Autonomy &amp; Execution Limits
                  </h2>
                  <p className="mt-0.5 text-xs text-secondary">
                    Govern MCP tool access with explicit Allowed, Ask, and
                    Denied policies plus per-run safety caps.
                  </p>
                </div>

                {/* Autonomy level segmented control */}
                <div>
                  <label className="block text-xs font-medium text-secondary">
                    Autonomy Level
                  </label>
                  <div className="mt-1.5 grid grid-cols-3 gap-2 rounded-lg border border-border-subtle bg-canvas p-1">
                    {(
                      [
                        ["manual", "Manual", "Ask before every tool"],
                        ["adaptive", "Adaptive", "Allowed runs; Ask writes"],
                        ["autonomous", "Autonomous", "Auto-run scoped tools"],
                      ] as const
                    ).map(([id, title, hint]) => {
                      const active = autonomy === id;
                      return (
                        <button
                          key={id}
                          type="button"
                          onClick={() => setAutonomy(id)}
                          className={`rounded-md px-3 py-2 text-left transition-colors ${
                            active
                              ? "bg-mint-bg text-mint"
                              : "text-secondary hover:bg-surface-elevated hover:text-primary"
                          }`}
                        >
                          <div className="text-xs font-semibold">{title}</div>
                          <div className="text-[10px] opacity-80">{hint}</div>
                        </button>
                      );
                    })}
                  </div>
                </div>

                {/* Connected MCP Servers + Per-tool permissions */}
                <div className="space-y-3">
                  <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
                    Connected MCP Servers &amp; Per-Tool Permissions
                  </div>

                  {availableServers.map((srv) => {
                    const checked = selectedMcpServers.includes(srv.id);
                    const toolNames = Object.keys(srv.permissions);
                    return (
                      <div
                        key={srv.id}
                        className="rounded-xl border border-border-subtle bg-canvas p-3.5"
                      >
                        <div className="flex items-center justify-between gap-3">
                          <div>
                            <div className="flex items-center gap-2">
                              <span className="text-[13px] font-medium text-primary">
                                {srv.label}
                              </span>
                              <StatusPill
                                tone={
                                  srv.status === "connected" ? "mint" : "amber"
                                }
                                dot
                                label={srv.status}
                              />
                            </div>
                            <p className="mt-0.5 text-xs text-secondary">
                              {srv.description}
                            </p>
                          </div>
                          <ToggleSwitch
                            checked={checked}
                            onChange={() => toggleServer(srv.id)}
                          />
                        </div>

                        {checked && toolNames.length > 0 && (
                          <div className="mt-3 divide-y divide-border-subtle rounded-lg border border-border-subtle bg-surface">
                            {toolNames.map((tName) => {
                              const key = `${srv.id}:${tName}`;
                              const perm =
                                toolPermissions[key] ??
                                srv.permissions[tName] ??
                                "ask";
                              return (
                                <div
                                  key={key}
                                  className="flex flex-wrap items-center justify-between gap-2 px-3 py-2"
                                >
                                  <div className="flex items-center gap-2">
                                    <span className="font-mono text-xs text-primary">
                                      {tName}
                                    </span>
                                    <PolicyBadge
                                      policy={permissionToPolicy(perm)}
                                    />
                                  </div>

                                  <div className="inline-flex rounded-md border border-border-subtle bg-canvas p-0.5">
                                    {(["allow", "ask", "deny"] as const).map(
                                      (opt) => (
                                        <button
                                          key={opt}
                                          type="button"
                                          onClick={() => setToolPolicy(key, opt)}
                                          className={`rounded px-2 py-0.5 text-[11px] font-medium capitalize ${
                                            perm === opt
                                              ? opt === "allow"
                                                ? "bg-mint-bg text-mint"
                                                : opt === "ask"
                                                  ? "bg-amber-bg text-amber"
                                                  : "bg-danger-bg text-danger"
                                              : "text-muted hover:text-primary"
                                          }`}
                                        >
                                          {opt}
                                        </button>
                                      ),
                                    )}
                                  </div>
                                </div>
                              );
                            })}
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>

                {/* Execution limits */}
                <div className="grid grid-cols-1 gap-3 border-t border-border-subtle pt-4 sm:grid-cols-3">
                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Max Tool Calls
                    </label>
                    <input
                      type="number"
                      min={1}
                      max={50}
                      value={maxToolCalls}
                      onChange={(e) => setMaxToolCalls(e.target.value)}
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Max Duration (mins)
                    </label>
                    <input
                      type="number"
                      min={1}
                      max={60}
                      value={maxDurationMins}
                      onChange={(e) => setMaxDurationMins(e.target.value)}
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
                    />
                  </div>
                  <div>
                    <label className="block text-xs font-medium text-secondary">
                      Execution Budget (USD)
                    </label>
                    <input
                      type="number"
                      min={0.01}
                      step={0.05}
                      value={executionBudgetUsd}
                      onChange={(e) => setExecutionBudgetUsd(e.target.value)}
                      className="mt-1.5 w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 font-mono text-xs text-primary focus:border-border-strong focus:outline-none"
                    />
                  </div>
                </div>

                {/* Personal Brain docs */}
                {memories.length > 0 && (
                  <div className="border-t border-border-subtle pt-4">
                    <div className="mb-2 text-xs font-medium text-secondary">
                      Personal Brain Context
                    </div>
                    <div className="flex flex-wrap gap-2">
                      {memories.map((m) => {
                        const active = selectedBrain.includes(m.path);
                        return (
                          <button
                            key={m.path}
                            type="button"
                            onClick={() => toggleBrain(m.path)}
                            className={`rounded-full border px-3 py-1 font-mono text-[11px] transition-colors ${
                              active
                                ? "border-mint/40 bg-mint-bg text-mint"
                                : "border-border-subtle bg-canvas text-secondary hover:border-border-strong"
                            }`}
                          >
                            {m.path}
                          </button>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>
            )}

            {step === 3 && (
              <div className="space-y-4 rounded-xl border border-border-subtle bg-surface p-5">
                <div className="flex items-start justify-between gap-3">
                  <div>
                    <h2 className="text-base font-semibold text-primary">
                      4. Synthetic Verification &amp; Activate
                    </h2>
                    <p className="mt-0.5 text-xs text-secondary">
                      Run a deterministic test against bundled synthetic receipt
                      fixtures before activating{" "}
                      <code className="font-mono text-primary">@{name}</code>.
                    </p>
                  </div>
                  <StatusPill
                    tone={testResult?.passed ? "mint" : "amber"}
                    dot
                    label={
                      testResult?.passed ? "Test passed" : "Test required"
                    }
                  />
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <input
                    type="text"
                    value={testPrompt}
                    onChange={(e) => setTestPrompt(e.target.value)}
                    className="min-w-0 flex-1 rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary focus:border-border-strong focus:outline-none"
                  />
                  <button
                    type="button"
                    onClick={() => void handleRunSyntheticTest()}
                    disabled={testing}
                    className="inline-flex items-center gap-1.5 rounded-lg bg-mint px-3.5 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
                  >
                    <Play className="h-3.5 w-3.5" strokeWidth={1.75} />
                    <span>{testing ? "Running…" : "Run test"}</span>
                  </button>
                </div>

                {testResult && (
                  <div className="space-y-4 rounded-xl border border-border-subtle bg-canvas p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="inline-flex items-center gap-1.5 text-xs font-medium text-primary">
                        <Sparkles
                          className="h-3.5 w-3.5 text-mint"
                          strokeWidth={1.75}
                        />
                        {testResult.statusMessage}
                      </span>
                      {testResult.citations.map((c) => (
                        <span
                          key={c.serverId}
                          className="inline-flex items-center gap-1 rounded-full border border-border-subtle bg-surface px-2.5 py-0.5 text-[11px] text-secondary"
                        >
                          <Mail
                            className="h-3 w-3 text-mint"
                            strokeWidth={1.75}
                          />
                          {c.label} · {c.count} sources
                        </span>
                      ))}
                    </div>

                    {/* Checklist */}
                    <div className="space-y-1.5">
                      {testResult.checks.map((chk) => (
                        <div
                          key={chk.label}
                          className="flex items-start justify-between gap-3 rounded-lg border border-border-subtle bg-surface px-3 py-2 text-xs"
                        >
                          <div className="flex items-center gap-2">
                            {chk.passed ? (
                              <CheckCircle2
                                className="h-4 w-4 shrink-0 text-mint"
                                strokeWidth={1.75}
                              />
                            ) : (
                              <XCircle
                                className="h-4 w-4 shrink-0 text-danger"
                                strokeWidth={1.75}
                              />
                            )}
                            <span className="font-medium text-primary">
                              {chk.label}
                            </span>
                          </div>
                          <span className="font-mono text-[11px] text-secondary">
                            {chk.detail}
                          </span>
                        </div>
                      ))}
                    </div>

                    {/* Preview response */}
                    <div className="rounded-lg border border-border-subtle bg-surface p-3">
                      <div className="mb-1.5 flex items-center justify-between text-[11px] text-muted">
                        <span>{testResult.currency} Summary Preview</span>
                        <span className="font-mono text-mint">
                          {testResult.totalMonthlyThb.toFixed(2)}{" "}
                          {testResult.currency}/mo
                        </span>
                      </div>
                      <pre className="overflow-x-auto whitespace-pre-wrap font-mono text-[11px] leading-relaxed text-primary">
                        {testResult.previewMarkdown}
                      </pre>
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>
        </div>

        {/* Sticky Right Preview / Permission Summary */}
        <aside className="hidden w-[320px] shrink-0 overflow-y-auto border-l border-border-subtle bg-sidebar p-5 lg:block">
          <div className="space-y-4">
            <div className="text-[11px] font-semibold uppercase tracking-wider text-muted">
              Permission Summary
            </div>

            <div className="space-y-2.5 rounded-xl border border-border-subtle bg-surface p-4 text-xs">
              <div className="flex items-center justify-between">
                <span className="text-muted">Agent</span>
                <span className="font-mono text-mint">@{name || "agent"}</span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted">Primary</span>
                <span className="truncate font-mono text-primary">
                  {primaryModel}
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted">Triage</span>
                <span className="truncate font-mono text-secondary">
                  {triageModel}
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted">Currency</span>
                <span className="font-mono text-primary">
                  {preferredCurrency}
                </span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted">Autonomy</span>
                <span className="capitalize text-primary">{autonomy}</span>
              </div>
              <div className="flex items-center justify-between">
                <span className="text-muted">Run Cap</span>
                <span className="font-mono text-primary">
                  {maxToolCalls} calls · ${executionBudgetUsd}
                </span>
              </div>
            </div>

            <div className="space-y-2 rounded-xl border border-border-subtle bg-surface p-4">
              <div className="flex items-center gap-1.5 text-xs font-medium text-primary">
                <ShieldCheck className="h-4 w-4 text-mint" strokeWidth={1.75} />
                Tool Policies ({selectedMcpServers.length} servers)
              </div>
              <div className="flex flex-wrap gap-1.5">
                <span className="rounded-full bg-mint-bg px-2 py-0.5 text-[11px] font-medium text-mint">
                  {permissionSummaryCounts.allow} Allowed
                </span>
                <span className="rounded-full bg-amber-bg px-2 py-0.5 text-[11px] font-medium text-amber">
                  {permissionSummaryCounts.ask} Ask
                </span>
                <span className="rounded-full bg-danger-bg px-2 py-0.5 text-[11px] font-medium text-danger">
                  {permissionSummaryCounts.deny} Denied
                </span>
              </div>
            </div>
          </div>
        </aside>
      </div>

      {/* Sticky Footer */}
      <div className="flex items-center justify-between border-t border-border-subtle bg-sidebar px-6 py-3.5">
        <button
          type="button"
          onClick={step === 0 ? onCancel : () => setStep((s) => s - 1)}
          className="rounded-lg border border-border-subtle bg-surface px-3.5 py-2 text-xs font-medium text-secondary transition-colors hover:border-border-strong hover:text-primary"
        >
          {step === 0 ? "Cancel" : "Back"}
        </button>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={saving || !slugValid}
            onClick={() => void persistAgent(false)}
            className="rounded-lg border border-border-strong bg-surface px-3.5 py-2 text-xs font-medium text-primary transition-colors hover:bg-surface-elevated disabled:opacity-50"
          >
            Save draft
          </button>

          {step < WIZARD_STEPS.length - 1 ? (
            <button
              type="button"
              disabled={!canContinue}
              onClick={() => setStep((s) => s + 1)}
              className="rounded-lg bg-mint px-4 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-50"
            >
              Continue
            </button>
          ) : (
            <button
              type="button"
              disabled={saving || !testResult?.passed}
              onClick={() => void persistAgent(true)}
              title={
                testResult?.passed
                  ? "Save and activate agent"
                  : "Run synthetic test first to enable activation"
              }
              className="rounded-lg bg-mint px-4 py-2 text-xs font-semibold text-mint-text transition-opacity hover:opacity-90 disabled:opacity-40"
            >
              {saving ? "Activating…" : "Activate agent"}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
