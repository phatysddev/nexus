import { type ToolPermission } from "../../../types";
import { saveAgent, testNativeAgent } from "../api";
import { type NativeAgentWizardProps } from "../native";
import { useNativeForm } from "./useNativeForm";
import { useRoutingMetadata } from "./useRoutingMetadata";

export function useNativeAgentWizard(props: NativeAgentWizardProps) {
  const form = useNativeForm(props);
  const routingMetadata = useRoutingMetadata(props.initialAgent, props.templateDraft);
  const {
    onSaved, inTauri, name, category,
    description, capabilities, routingExample, setProvider,
    provider, primaryModel, setPrimaryModel, triageModel,
    setTriageModel, temperature, systemPrompt, preferredCurrency,
    outputFormat, includeSourceRefs, reportUncertainty, autonomy,
    selectedMcpServers, setSelectedMcpServers, toolPermissions, setToolPermissions,
    setSelectedBrain, selectedBrain, maxToolCalls, maxDurationMins,
    executionBudgetUsd, testPrompt, setTesting, setTestResult,
    setSaving, setError, slugValid,
  } = form;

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
        ...routingMetadata.metadata,
        name: name.trim(),
        description: description.trim(),
        icon: props.initialAgent?.icon ?? props.templateDraft?.icon,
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
        routingExamples: routingExample.split("\n").map((line) => line.trim()).filter(Boolean),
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

  return {
    routingMetadata,
    ...form,
    handleProviderChange, toggleServer, toggleBrain, setToolPolicy,
    handleRunSyntheticTest, persistAgent,
  };
}

export type NativeAgentWizardModel = ReturnType<typeof useNativeAgentWizard>;
