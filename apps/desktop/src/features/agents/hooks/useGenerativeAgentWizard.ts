import { useState } from "react";
import type {
  AgentRunOutput,
  ReferenceImageEntry,
  ReferencePrivacyTier,
  ToolPermission,
  VariantFidelity,
} from "../../../types";
import {
  deleteAgentReferenceImage,
  isTauriRuntime,
  runGenerativeAgent,
  saveAgent,
  updateReferencePrivacyTier,
  uploadAgentReferenceImage,
} from "../api";
import {
  type GenerativeAgentWizardProps,
  DEFAULT_STYLE_PROMPT,
  DEFAULT_SYSTEM_PROMPT,
  aspectRatioToSize,
} from "../generative";
import { useRoutingMetadata } from "./useRoutingMetadata";

export function useGenerativeAgentWizard({
  initialAgent,
  templateDraft,
  memories,
  onCancel,
  onSaved,
  onAfterTest,
}: GenerativeAgentWizardProps) {
  const isEditing = Boolean(initialAgent);
  const routingMetadata = useRoutingMetadata(initialAgent, templateDraft);
  const [step, setStep] = useState(0);

  // Step 1: Identity
  const [name, setName] = useState(initialAgent?.name ?? templateDraft?.name ?? "pixel-gen-style");
  const [category, setCategory] = useState(
    initialAgent?.category ?? templateDraft?.category ?? "Game Assets",
  );
  const [description, setDescription] = useState(
    initialAgent?.description ?? templateDraft?.description ??
      "Generates consistent pixel-art game assets that follow the project's Art Bible.",
  );
  const [outputType, setOutputType] = useState(
    initialAgent?.outputType ?? templateDraft?.outputType ?? "Image Generation",
  );
  const [capabilities, setCapabilities] = useState(
    templateDraft ? templateDraft.capabilities.join(", ") : initialAgent?.capabilities.length
      ? initialAgent.capabilities.join(", ")
      : "sprites, character-art, palette-lock, transparent-bg",
  );
  const [routingExample, setRoutingExample] = useState(
    (initialAgent?.routingExamples ?? templateDraft?.routingExamples)?.join("\n") ??
      "Create a Pixel Art mage character for my game",
  );

  // Step 2: Configuration
  const [imageModel, setImageModel] = useState(() => {
    const raw = initialAgent?.imageModel;
    if (!raw || raw === "openai/gpt-image-1") {
      return "openai/gpt-image-2.5-sunburst";
    }
    return raw;
  });
  const [enhancerModel, setEnhancerModel] = useState(
    initialAgent?.promptEnhancerModel ?? "openai/gpt-6.1-terra",
  );
  const [systemPrompt, setSystemPrompt] = useState(
    (initialAgent?.systemPrompt || templateDraft?.systemPrompt) ?? DEFAULT_SYSTEM_PROMPT,
  );
  const [stylePrompt, setStylePrompt] = useState(
    initialAgent?.stylePrompt ?? templateDraft?.stylePrompt ?? DEFAULT_STYLE_PROMPT,
  );
  const [aspectRatio, setAspectRatio] = useState(
    initialAgent?.aspectRatio ?? "1:1 (1024x1024)",
  );
  const [outputFormat, setOutputFormat] = useState(
    initialAgent?.outputFormat ?? "PNG",
  );
  const [backgroundMode, setBackgroundMode] = useState(
    initialAgent?.background ?? "Transparent",
  );
  const [imagesPerRun, setImagesPerRun] = useState(
    initialAgent?.imagesPerRun ? String(initialAgent.imagesPerRun) : "1",
  );
  const [styleRefs, setStyleRefs] = useState(
    initialAgent?.styleReferences.join(", ") ?? "",
  );
  const [referenceImages, setReferenceImages] = useState<ReferenceImageEntry[]>(
    initialAgent?.referenceImages ?? [],
  );
  const [primaryReferenceId, setPrimaryReferenceId] = useState<string | null>(
    initialAgent?.referenceImages[0]?.id ?? null,
  );
  const [referencePreviews, setReferencePreviews] = useState<
    Record<string, string>
  >({});
  const [uploadingRef, setUploadingRef] = useState(false);
  const [variantCount, setVariantCount] = useState<number>(
    initialAgent?.variantDefaults?.count ?? 4,
  );
  const [variantFidelity, setVariantFidelity] = useState<VariantFidelity>(
    initialAgent?.variantDefaults?.fidelity ?? "balanced",
  );
  const [preservePalette, setPreservePalette] = useState<boolean>(
    initialAgent?.variantDefaults?.preserve_palette ?? true,
  );

  // Step 3: Tools & Trust
  const [outputDestination, setOutputDestination] = useState(
    initialAgent?.outputDestination ?? "",
  );
  const [refImagePolicy, setRefImagePolicy] = useState<"allowed" | "ask">(
    initialAgent?.referenceImagePolicy === "ask" ? "ask" : "allowed",
  );
  const [referenceTransferPolicy, setReferenceTransferPolicy] =
    useState<ToolPermission>(initialAgent?.referenceTransferPolicy ?? "ask");
  const [selectedBrain, setSelectedBrain] = useState<string[]>(
    initialAgent?.brain.length
      ? initialAgent.brain
      : templateDraft ? [] : ["projects/game-art-bible.md"],
  );
  const [genBudgetCap, setGenBudgetCap] = useState(
    initialAgent?.generationBudgetCap ?? "$10.00 / month",
  );

  // Step 4: Test & Activate
  const [testPrompt, setTestPrompt] = useState(
    templateDraft?.routingExamples[0] ?? "Create a Pixel Art mage character holding a glowing emerald staff",
  );
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<AgentRunOutput | null>(null);
  const [testAccepted, setTestAccepted] = useState(false);
  const [previewOpen, setPreviewOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const normalizedSlug = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  const slugValid = /^[a-z0-9-]+$/.test(normalizedSlug);

  const defaultDestination =
    normalizedSlug === "pixel-gen-style"
      ? "Pixel-Gen"
      : normalizedSlug || "agent";
  const effectiveOutputSubdir =
    outputDestination.trim() || defaultDestination;
  const artifactFolder = `~/.config/nexus/artifacts/${effectiveOutputSubdir}`;

  function toggleBrainDoc(path: string) {
    setSelectedBrain((prev) =>
      prev.includes(path) ? prev.filter((p) => p !== path) : [...prev, path],
    );
  }

  async function handleUploadReferenceFiles(fileList: FileList | File[]) {
    if (!isTauriRuntime()) {
      setError("Reference image upload requires the Tauri desktop runtime.");
      return;
    }
    const files = Array.from(fileList);
    if (files.length === 0) return;

    setUploadingRef(true);
    setError(null);
    try {
      for (const file of files) {
        const dataUrl = await new Promise<string>((resolve, reject) => {
          const reader = new FileReader();
          reader.onload = () => resolve(String(reader.result ?? ""));
          reader.onerror = () => reject(new Error(`Failed to read ${file.name}`));
          reader.readAsDataURL(file);
        });
        const entry = await uploadAgentReferenceImage({
          agentId: normalizedSlug || "pixel-gen-style",
          filename: file.name,
          dataBase64: dataUrl,
          privacyTier: "private",
        });
        setReferenceImages((prev) => [...prev, entry]);
        setReferencePreviews((prev) => ({ ...prev, [entry.id]: dataUrl }));
        setPrimaryReferenceId((prev) => prev ?? entry.id);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setUploadingRef(false);
    }
  }

  async function handleDeleteReference(refId: string) {
    setError(null);
    if (isTauriRuntime() && isEditing) {
      try {
        await deleteAgentReferenceImage(normalizedSlug, refId);
      } catch {
        // Entry may not be persisted to frontmatter yet; still remove locally.
      }
    }
    setReferenceImages((prev) => prev.filter((r) => r.id !== refId));
    setPrimaryReferenceId((prev) => (prev === refId ? null : prev));
  }

  async function handleToggleReferencePrivacy(
    refId: string,
    nextTier: ReferencePrivacyTier,
  ) {
    setError(null);
    if (isTauriRuntime() && isEditing) {
      try {
        const updated = await updateReferencePrivacyTier(
          normalizedSlug,
          refId,
          nextTier,
        );
        setReferenceImages((prev) =>
          prev.map((r) => (r.id === refId ? updated : r)),
        );
        return;
      } catch {
        // Fall through to local update for unsaved drafts.
      }
    }
    setReferenceImages((prev) =>
      prev.map((r) => (r.id === refId ? { ...r, privacy_tier: nextTier } : r)),
    );
  }

  async function handleRunTest() {
    if (!isTauriRuntime()) {
      setError("Test generation requires the Tauri desktop runtime.");
      return;
    }
    if (!testPrompt.trim()) return;

    setError(null);
    setTestAccepted(false);
    setTesting(true);
    try {
      const res = await runGenerativeAgent({
        agentName: normalizedSlug || "pixel-gen-style",
        prompt: testPrompt.trim(),
        temporary: true,
        systemPrompt,
        stylePrompt,
        promptEnhancerModel: enhancerModel,
        imageModel,
        brain: selectedBrain,
        artifactSubdir: effectiveOutputSubdir,
        size: aspectRatioToSize(aspectRatio),
      });
      setTestResult(res);
      await onAfterTest?.();
    } catch (e) {
      setError(String(e));
    } finally {
      setTesting(false);
    }
  }

  async function handleSave(activate: boolean) {
    if (!slugValid) {
      setError("Agent slug must contain lowercase letters, digits, or hyphens.");
      return;
    }
    if (!isTauriRuntime()) {
      setError("Saving agents requires the Tauri desktop runtime.");
      return;
    }

    setError(null);
    setSaving(true);
    try {
      const parsedImagesPerRun = Number.parseInt(imagesPerRun, 10);
      const saved = await saveAgent({
        ...routingMetadata.metadata,
        name: normalizedSlug,
        description: description.trim(),
        icon: initialAgent?.icon ?? templateDraft?.icon,
        archetype: "generative",
        tier: "imageGen",
        promptEnhancerModel: enhancerModel.trim() || null,
        imageModel: imageModel.trim() || null,
        stylePrompt: stylePrompt.trim() || null,
        styleReferences: styleRefs
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        enabled: activate,
        brain: selectedBrain,
        systemPrompt: systemPrompt.trim(),
        category: category.trim() || null,
        outputType: outputType.trim() || null,
        capabilities: capabilities
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        routingExamples: routingExample.split("\n").map((line) => line.trim()).filter(Boolean),
        aspectRatio: aspectRatio.trim() || null,
        outputFormat: outputFormat.trim() || null,
        background: backgroundMode.trim() || null,
        imagesPerRun: Number.isFinite(parsedImagesPerRun)
          ? parsedImagesPerRun
          : 1,
        outputDestination: effectiveOutputSubdir,
        referenceImagePolicy: refImagePolicy,
        generationBudgetCap: genBudgetCap.trim() || null,
        referenceImages,
        variantDefaults: {
          count: variantCount,
          fidelity: variantFidelity,
          preserve_palette: preservePalette,
          aspect_ratio: aspectRatio.trim() || "1:1 (1024x1024)",
        },
        referenceTransferPolicy,
      });
      await onSaved(saved);
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  const inputClass =
    "w-full rounded-lg border border-border-subtle bg-canvas px-3 py-2 text-[13px] text-primary placeholder:text-muted focus:border-border-strong focus:outline-none";

  return {
    routingMetadata,
    initialAgent, memories, onCancel, isEditing,
    step, setStep, name, setName,
    category, setCategory, description, setDescription,
    outputType, setOutputType, capabilities, setCapabilities,
    routingExample, setRoutingExample, imageModel, setImageModel,
    enhancerModel, setEnhancerModel, systemPrompt, setSystemPrompt,
    stylePrompt, setStylePrompt, aspectRatio, setAspectRatio,
    outputFormat, setOutputFormat, backgroundMode, setBackgroundMode,
    imagesPerRun, setImagesPerRun, styleRefs, setStyleRefs,
    referenceImages, primaryReferenceId, setPrimaryReferenceId,
    referencePreviews, uploadingRef, variantCount, setVariantCount,
    variantFidelity, setVariantFidelity, preservePalette, setPreservePalette,
    outputDestination, setOutputDestination, refImagePolicy, setRefImagePolicy,
    referenceTransferPolicy, setReferenceTransferPolicy,
    selectedBrain, genBudgetCap, setGenBudgetCap, testPrompt,
    setTestPrompt, testing, testResult, setTestAccepted,
    testAccepted, setPreviewOpen, previewOpen, saving,
    setError, error, normalizedSlug, slugValid,
    defaultDestination, artifactFolder, toggleBrainDoc,
    handleUploadReferenceFiles, handleDeleteReference,
    handleToggleReferencePrivacy, handleRunTest,
    handleSave, inputClass,
  };
}

export type GenerativeAgentWizardModel = ReturnType<typeof useGenerativeAgentWizard>;
