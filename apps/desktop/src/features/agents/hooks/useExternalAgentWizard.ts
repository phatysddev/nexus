import { useState } from "react";
import type {
  AdapterConnectionTestResult,
  AdapterDetectionResult,
  ExternalAdapterKind,
  SandboxValidationResult,
  ToolPermission,
} from "../../../types";
import {
  isTauriRuntime,
  pickDirectory,
  runAdapterPreflight,
  saveAgent,
  testExternalAdapter,
  updateExternalAdapterConfig,
  validateExternalSandbox,
} from "../api";
import {
  EXTERNAL_ADAPTERS,
  buildExternalSaveInput,
  type ExternalAgentWizardProps,
} from "../external";
import { useExternalForm } from "./useExternalForm";
import { useRoutingMetadata } from "./useRoutingMetadata";

export function useExternalAgentWizard({
  initialAgent,
  templateDraft,
  memories,
  projects,
  onSaved,
}: ExternalAgentWizardProps) {
  const form = useExternalForm(initialAgent, projects, templateDraft);
  const routingMetadata = useRoutingMetadata(initialAgent, templateDraft);
  const [step, setStep] = useState(0);
  const [syntheticMode, setSyntheticMode] = useState(false);
  const [extraArgsInput, setExtraArgsInput] = useState("");
  const [detecting, setDetecting] = useState(false);
  const [savingOverride, setSavingOverride] = useState(false);
  const [testingConn, setTestingConn] = useState(false);
  const [validating, setValidating] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [detection, setDetection] = useState<AdapterDetectionResult | null>(null);
  const [connectionTest, setConnectionTest] =
    useState<AdapterConnectionTestResult | null>(null);
  const [validationResult, setValidationResult] =
    useState<SandboxValidationResult | null>(null);

  function selectAdapter(next: ExternalAdapterKind) {
    form.setAdapter(next);
    setDetection(null);
    setConnectionTest(null);
    setValidationResult(null);
    if (!form.isEditing && !templateDraft) {
      const meta = EXTERNAL_ADAPTERS.find((a) => a.id === next);
      if (meta) {
        form.setName(meta.defaultSlug);
        form.setDescription(meta.defaultDescription);
        form.setSystemPrompt(meta.defaultInstructions);
      }
    }
  }

  function handleSelectProject(nextId: string) {
    form.setProjectId(nextId);
    const match = projects.find((p) => p.id === nextId);
    if (match) {
      form.setWorkspacePath(match.rootPath);

      if (match.brainDoc && !form.selectedBrain.includes(match.brainDoc)) {
        form.setSelectedBrain((prev) => [...prev, match.brainDoc!]);
      }
    }
    setValidationResult(null);
  }

  async function handlePickWorkspace() {
    if (!isTauriRuntime()) return;
    setError(null);
    try {
      const picked = await pickDirectory();
      if (picked) {
        form.setWorkspacePath(picked);
        setValidationResult(null);
      }
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleDetect() {
    if (!isTauriRuntime()) return;
    setDetecting(true);
    setError(null);
    try {
      const [res] = await runAdapterPreflight({
        adapter: form.adapter,
        executablePath: form.executablePath.trim() || null,
        synthetic: syntheticMode,
      });
      if (res) {
        setDetection(res);
        setExtraArgsInput(res.extraArgs.join(" "));
        const resolved = res.binaryPath ?? res.executablePath;
        if (resolved && !form.executablePath.trim() && !res.synthetic) {
          form.setExecutablePath(resolved);
        }
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setDetecting(false);
    }
  }

  async function handleSaveAdapterOverride() {
    if (!isTauriRuntime()) return;
    setSavingOverride(true);
    setError(null);
    try {
      await updateExternalAdapterConfig({
        adapter: form.adapter,
        executablePath: form.executablePath.trim() || null,
        extraArgs: extraArgsInput.split(/\s+/).map((s) => s.trim()).filter(Boolean),
      });
      await handleDetect();
    } catch (e) {
      setError(String(e));
    } finally {
      setSavingOverride(false);
    }
  }

  async function handleTestConnection() {
    if (!isTauriRuntime()) return;
    setTestingConn(true);
    setError(null);
    try {
      const res = await testExternalAdapter(
        form.adapter,
        form.executablePath.trim() || null,
        syntheticMode,
      );
      setConnectionTest(res);
    } catch (e) {
      setError(String(e));
    } finally {
      setTestingConn(false);
    }
  }

  async function handleValidateSandbox() {
    if (!isTauriRuntime()) return;
    setValidating(true);
    setError(null);
    try {
      const res = await validateExternalSandbox({
        adapter: form.adapter,
        workspacePath: form.workspacePath.trim() || null,
        workspaceAccess: form.workspaceAccess,
        executablePath: form.executablePath.trim() || null,
        synthetic: syntheticMode,
      });
      setValidationResult(res);
    } catch (e) {
      setError(String(e));
    } finally {
      setValidating(false);
    }
  }

  function setToolPolicy(key: string, policy: ToolPermission) {
    form.setToolPermissions((prev) => ({ ...prev, [key]: policy }));
  }

  function toggleMcp(id: string) {
    form.setSelectedMcp((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  }

  function toggleBrain(path: string) {
    form.setSelectedBrain((prev) =>
      prev.includes(path) ? prev.filter((item) => item !== path) : [...prev, path],
    );
  }

  const slugValid = /^[a-z0-9-]+$/.test(form.name.trim());
  const canContinue =
    step === 0
      ? slugValid && form.description.trim().length > 0
      : step === 1
        ? form.systemPrompt.trim().length > 0
        : true;

  const permissionCounts = Object.values(form.toolPermissions).reduce(
    (acc, policy) => {
      acc[policy] += 1;
      return acc;
    },
    { allow: 0, ask: 0, deny: 0 },
  );

  async function persistAgent(enabled: boolean) {
    if (!isTauriRuntime()) return;
    setSaving(true);
    setError(null);
    try {
      const saved = await saveAgent({
        ...buildExternalSaveInput(form, enabled),
        ...routingMetadata.metadata,
        icon: initialAgent?.icon ?? templateDraft?.icon,
        routingExamples: templateDraft?.routingExamples,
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
    setWorkspaceAccess: (mode: typeof form.workspaceAccess) => {
      form.setWorkspaceAccess(mode);
      setValidationResult(null);
    },
    memories, projects, step, setStep, selectAdapter, handleSelectProject,
    setToolPolicy, permissionCounts, toggleMcp, toggleBrain,
    syntheticMode, setSyntheticMode, extraArgsInput, setExtraArgsInput,
    detecting, savingOverride, testingConn, validating, saving, error,
    detection, connectionTest, validationResult, slugValid, canContinue,
    handlePickWorkspace, handleDetect, handleSaveAdapterOverride,
    handleTestConnection, handleValidateSandbox, persistAgent,
  };
}

export type ExternalAgentWizardModel = ReturnType<typeof useExternalAgentWizard>;
