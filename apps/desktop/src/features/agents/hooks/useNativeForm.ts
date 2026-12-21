import { useEffect, useMemo, useState } from "react";
import { type AutonomyLevel, type McpServerSummary, type NativeSyntheticTestResult, type ToolPermission } from "../../../types";
import { isTauriRuntime, listMcpServers } from "../api";
import { type NativeAgentWizardProps, DEFAULT_SYSTEM_PROMPT, DEFAULT_TOOL_PERMISSIONS, FALLBACK_SERVERS } from "../native";

export function useNativeForm({
  initialAgent,
  templateDraft,
  memories,
  onCancel,
  onSaved,
}: NativeAgentWizardProps) {
  const isEditing = Boolean(initialAgent);
  const inTauri = isTauriRuntime();
  const [step, setStep] = useState(0);

  // Step 1: Identity
  const [name, setName] = useState(initialAgent?.name ?? templateDraft?.name ?? "my-subscription");
  const [category, setCategory] = useState(
    initialAgent?.category ?? templateDraft?.category ?? "Personal Finance",
  );
  const [description, setDescription] = useState(
    initialAgent?.description ?? templateDraft?.description ??
      "Tracks recurring online subscriptions from authorized Gmail receipts and summarizes monthly spend in THB.",
  );
  const [capabilities, setCapabilities] = useState(
    templateDraft ? templateDraft.capabilities.join(", ") : initialAgent?.capabilities.length
      ? initialAgent.capabilities.join(", ")
      : "subscription-audit, receipt-filtering, thb-conversion",
  );
  const [routingExample, setRoutingExample] = useState(
    (initialAgent?.routingExamples ?? templateDraft?.routingExamples)?.join("\n") ??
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
    (initialAgent?.systemPrompt || templateDraft?.systemPrompt) ?? DEFAULT_SYSTEM_PROMPT,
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
      : templateDraft ? [] : ["gmail", "google-sheets"],
  );
  const [toolPermissions, setToolPermissions] = useState<
    Record<string, ToolPermission>
  >(() =>
    initialAgent && Object.keys(initialAgent.toolPermissions).length > 0
      ? { ...initialAgent.toolPermissions }
      : { ...DEFAULT_TOOL_PERMISSIONS },
  );
  const [selectedBrain, setSelectedBrain] = useState<string[]>(
    initialAgent?.brain.length ? initialAgent.brain : templateDraft ? [] : ["profile.md"],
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
    (initialAgent?.routingExamples ?? templateDraft?.routingExamples)?.[0] ??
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

  return {
    initialAgent, memories, onCancel, onSaved,
    isEditing, inTauri, step, setStep,
    name, setName, category, setCategory,
    description, setDescription, capabilities, setCapabilities,
    routingExample, setRoutingExample, setProvider, provider,
    primaryModel, setPrimaryModel, triageModel, setTriageModel,
    temperature, setTemperature, systemPrompt, setSystemPrompt,
    preferredCurrency, setPreferredCurrency, outputFormat, setOutputFormat,
    includeSourceRefs, setIncludeSourceRefs, reportUncertainty, setReportUncertainty,
    autonomy, setAutonomy, availableServers, selectedMcpServers,
    setSelectedMcpServers, toolPermissions, setToolPermissions, setSelectedBrain,
    selectedBrain, maxToolCalls, setMaxToolCalls, maxDurationMins,
    setMaxDurationMins, executionBudgetUsd, setExecutionBudgetUsd, testPrompt,
    setTestPrompt, setTesting, testing, setTestResult,
    testResult, setSaving, saving, setError,
    error, slugValid, canContinue, permissionSummaryCounts,
  };
}
