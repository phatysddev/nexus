import { useState } from "react";
import type {
  AdapterConnectionTestResult,
  AdapterDetectionResult,
  ExternalAdapterKind,
  SandboxValidationResult,
  ToolPermission,
} from "../../../types";
import {
  detectExternalAdapter,
  isTauriRuntime,
  pickDirectory,
  saveAgent,
  testExternalAdapter,
  validateExternalSandbox,
} from "../api";
import { EXTERNAL_ADAPTERS, type ExternalAgentWizardProps } from "../external";
import { useExternalForm } from "./useExternalForm";

export function useExternalAgentWizard({
  initialAgent,
  memories,
  projects,
  onSaved,
}: ExternalAgentWizardProps) {
  const form = useExternalForm(initialAgent, projects);
  const [step, setStep] = useState(0);
  const [syntheticMode, setSyntheticMode] = useState(false);
  const [detecting, setDetecting] = useState(false);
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
    if (!form.isEditing) {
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
      const res = await detectExternalAdapter(
        form.adapter,
        form.executablePath.trim() || null,
        syntheticMode,
      );
      setDetection(res);
      if (res.executablePath && !form.executablePath.trim() && !res.synthetic) {
        form.setExecutablePath(res.executablePath);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setDetecting(false);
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
        name: form.name.trim(),
        description: form.description.trim(),
        archetype: "external",
        enabled,
        brain: form.selectedBrain,
        systemPrompt: form.systemPrompt.trim(),
        category: form.category.trim() || null,
        capabilities: form.capabilitiesInput
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        mcpServers: form.selectedMcp,
        toolPermissions: form.toolPermissions,
        adapter: form.adapter,
        executionRuntime: form.executionRuntime,
        projectId: form.projectId.trim() || null,
        workspacePath: form.workspacePath.trim() || null,
        workspaceAccess: form.workspaceAccess,
        executablePath: form.executablePath.trim() || null,
        timeoutMins: Math.max(1, Number(form.timeoutMins) || 30),
        maxConcurrentRuns: Math.max(1, Number(form.maxConcurrentRuns) || 1),
        sessionStrategy: form.sessionStrategy,
      });
      await onSaved(saved);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  return {
    ...form,
    setWorkspaceAccess: (mode: typeof form.workspaceAccess) => {
      form.setWorkspaceAccess(mode);
      setValidationResult(null);
    },
    memories,
    projects,
    step,
    setStep,
    selectAdapter,
    handleSelectProject,
    setToolPolicy,
    permissionCounts,
    toggleMcp,
    toggleBrain,
    syntheticMode,
    setSyntheticMode,
    detecting,
    testingConn,
    validating,
    saving,
    error,
    detection,
    connectionTest,
    validationResult,
    slugValid,
    canContinue,
    handlePickWorkspace,
    handleDetect,
    handleTestConnection,
    handleValidateSandbox,
    persistAgent,
  };
}

export type ExternalAgentWizardModel = ReturnType<typeof useExternalAgentWizard>;
