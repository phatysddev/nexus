import { useLiveChat } from "./useLiveChat";
import { useRef, useState, type Dispatch, type SetStateAction } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { ChatOutput, GenerateVariantsOutput } from "../../../types";
import { generateAssetVariants, isTauriRuntime, sendChat } from "../api";
import { newId, type AttachedImage, type ChatRunActivity, type UiMessage } from "../chat";

interface ChatRequests {
  conversationId: string;
  projectId?: string;
  activeArtifactId?: string;
  messages: UiMessage[];
  setMessages: Dispatch<SetStateAction<UiMessage[]>>;
  setDraft: (value: string) => void;
  attachedImages: AttachedImage[];
  setAttachedImages: (images: AttachedImage[]) => void;
  selectedAgent?: string;
  selectedModel: string;
  autoRoute: boolean;
  temporaryChat: boolean;
  localOnlyActive: boolean;
  setError: (message: string | null) => void;
  onAfterSend: () => Promise<void>;
  onTurnStarted?: () => void;
  onTurnCompleted?: (threadId?: string | null) => void;
}

type TurnResponse = Omit<UiMessage, "id" | "role" | "sourcePrompt" | "createdAt"> & {
  persistedThreadId?: string | null;
};

function variantResponse(
  result: GenerateVariantsOutput,
  content: string,
  variantLineageLabel?: string | null,
): TurnResponse {
  return {
    agent: result.agent,
    steps: result.steps,
    content,
    runId: result.runId,
    imageModel: result.model,
    enhancedPrompt: result.promptUsed,
    variants: result.variants,
    exifStripped: result.exifStripped,
    editedFrom: result.editedFrom,
    variantLineageLabel: variantLineageLabel ?? null,
    costUsd: result.costUsd,
    fellBack: result.fellBack,
    statusMessage: result.statusMessage,
    pendingApprovals: result.pendingApprovals,
    persistedThreadId: result.threadId,
  };
}

function chatResponse(result: ChatOutput): TurnResponse {
  const { agentRun, variantsRun, goalResult, routingDecision } = result;
  // Project selection, orchestration and variant outputs carry default chat counters.
  const hasChatUsage = Boolean(result.model && !variantsRun && !goalResult && !result.needsProject);
  return {
    agent: routingDecision?.selectedAgentId ?? agentRun?.agent ?? variantsRun?.agent,
    routingDecision: routingDecision ?? undefined,
    needsProject: result.needsProject,
    editSourceChoices: result.editSourceChoices,
    content: result.content,
    model: variantsRun ? undefined : result.model || goalResult?.plan.modelUsed,
    tier: result.tier || undefined,
    requestedTier: result.requestedTier || undefined,
    runId: variantsRun?.runId ?? agentRun?.artifactId ?? result.runId ?? undefined,
    imageModel: agentRun?.imageModel ?? variantsRun?.model ?? result.imageModel,
    imageMimeType: agentRun?.imageMimeType ?? result.imageMimeType ?? null,
    enhancedPrompt: agentRun?.enhancedPrompt ?? variantsRun?.promptUsed ?? result.enhancedPrompt,
    imageDataUrl: agentRun?.imageDataUrl ?? result.imageDataUrl,
    artifactPath: agentRun?.artifactPath ?? goalResult?.artifactPath ?? result.artifactPath,
    artifactId: agentRun?.artifactId ?? result.artifactId,
    editedFrom: variantsRun?.editedFrom ?? result.editedFrom,
    variants: variantsRun?.variants,
    exifStripped: variantsRun?.exifStripped ?? (agentRun?.artifactId ? false : result.exifStripped ?? undefined),
    brainSources: result.brainSources,
    brainCitations: result.brainCitations,
    inputTokens: hasChatUsage ? result.inputTokens : undefined,
    cachedTokens: hasChatUsage ? result.cachedTokens : undefined,
    outputTokens: hasChatUsage ? result.outputTokens : undefined,
    costUsd: variantsRun?.costUsd ?? (hasChatUsage ? result.costUsd : undefined),
    fellBack: result.fellBack,
    statusMessage: agentRun?.statusMessage ?? variantsRun?.statusMessage ?? result.statusMessage,
    toolCalls: agentRun?.toolCalls ?? result.toolCalls,
    citations: agentRun?.citations ?? result.citations,
    pendingApprovals: agentRun?.pendingApprovals ?? variantsRun?.pendingApprovals ??
      (goalResult?.pendingApproval ? [goalResult.pendingApproval] : result.pendingApprovals ?? []),
    goalResult: goalResult ?? undefined,
    steps: result.steps,
    ttftMs: result.ttftMs,
    totalMs: result.totalMs,
    persistedThreadId: result.threadId,
  };
}

export function useChatRequests({
  conversationId, projectId, activeArtifactId, messages, setMessages, setDraft, attachedImages, setAttachedImages,
  selectedAgent, selectedModel, autoRoute, temporaryChat, localOnlyActive, setError, onAfterSend,
  onTurnStarted, onTurnCompleted,
}: ChatRequests) {
  const [sending, setSending] = useState(false);
  const requestInFlight = useRef(false);
  const { activity, setActivity, active, stop, dispose } = useLiveChat(conversationId, setError);

  async function runTurn(
    prompt: string,
    kind: ChatRunActivity["kind"],
    requestedAgent: string | undefined,
    request: (id: string) => Promise<TurnResponse>,
  ) {
    const run = { id: newId(), startedAt: performance.now(), kind, requestedAgent };
    const stream = active.current = { id: run.id, thread: conversationId, text: "", shown: 0, frame: 0, stopped: false };
    requestInFlight.current = true;
    setSending(true);
    setActivity(run);
    setError(null);
    onTurnStarted?.();
    try {
      const { persistedThreadId, ...response } = await request(run.id);
      if (active.current !== stream) return;
      setMessages((previous) => [...previous, {
        ...response, id: run.id, role: "assistant",
        sourcePrompt: prompt, createdAt: Date.now(),
      }]);
      setActivity(null);
      onTurnCompleted?.(persistedThreadId);
      void onAfterSend().catch(error => setError(redactSecrets(String(error))));
    } catch (error) {
      if (active.current !== stream) return;
      if (stream.stopped || /emergency[_ -]stop|chat stopped/i.test(String(error))) {
        setMessages(prev => [...prev, { id: run.id, role: "assistant", content: stream.text,
          statusMessage: "Stopped", createdAt: Date.now() }]);
        setActivity(null);
        onTurnCompleted?.();
        return;
      }
      const failure = redactSecrets(String(error)) || "Execution failed";
      setActivity((current) => ({
        ...run, streamingContent: stream.text, routingDecision: current?.routingDecision, failure,
        steps: current?.steps?.map(step => step.status === "running"
          ? { ...step, status: "error", detail: failure } : step),
      }));
    } finally {
      dispose(stream);
      requestInFlight.current = false;
      setSending(false);
    }
  }

  async function handleGenerateMoreVariants(
    sourcePrompt: string,
    parentArtifactId: string,
    refPath?: string,
  ) {
    if (!isTauriRuntime() || requestInFlight.current) return;
    await runTurn(sourcePrompt, "variants", selectedAgent, async (id) => {
      const result = await generateAssetVariants({
        conversationId,
        agentName: selectedAgent,
        prompt: sourcePrompt,
        parentArtifactId,
        localOnly: localOnlyActive,
        temporary: temporaryChat,
      }, id);
      const lineageLabel = refPath?.split(/[/\\]/).pop() ?? null;
      return variantResponse(result, result.pendingApprovals.length > 0
        ? "Cloud image transfer paused at the Approval Gate."
        : `Generated ${result.variants.length} additional asset variant(s).`, lineageLabel);
    });
  }

  async function submitPrompt(rawPrompt: string, options?: { general?: boolean; agent?: string; projectId?: string; sourceArtifactId?: string }) {
    const prompt = rawPrompt.trim();
    if (!prompt || requestInFlight.current) return;
    if (!isTauriRuntime()) {
      setError("Tauri backend is not attached in standalone browser preview.");
      return;
    }

    const currentAttachments = options ? [] : attachedImages;
    const agentName = options?.general ? undefined : options?.agent ?? selectedAgent;
    const shouldRoute = !options?.general && autoRoute;
    const withVariantReferences = currentAttachments.some((image) => image.variantReference);
    setDraft("");
    if (!options) setAttachedImages([]);
    setMessages((previous) => [...previous, {
      id: newId(), createdAt: Date.now(), role: "user", content: prompt, agent: agentName,
    }]);

    await runTurn(prompt, withVariantReferences ? "variants" : shouldRoute ? "route" : "reply", agentName, async (id) => {
      if (withVariantReferences) {
        const result = await generateAssetVariants({
          conversationId,
          agentName: selectedAgent,
          prompt,
          referenceArtifactIds: currentAttachments.flatMap(({ artifactId }) => artifactId ? [artifactId] : []),
          referencePaths: currentAttachments.flatMap(({ artifactId, filePath }) => !artifactId && filePath ? [filePath] : []),
          referenceUploads: currentAttachments.filter((image) => !image.artifactId && !image.filePath)
            .map(({ filename, dataUrl }) => ({ filename, dataBase64: dataUrl })),
          localOnly: localOnlyActive,
          temporary: temporaryChat,
        }, id);
        const firstRef = currentAttachments[0]?.filename;
        const lineageLabel = firstRef
          ? (currentAttachments.length > 1 ? `${firstRef} (+${currentAttachments.length - 1} ref)` : firstRef)
          : null;
        return variantResponse(result, result.pendingApprovals.length > 0
          ? "Private reference image transfer paused at the Approval Gate."
          : `Generated ${result.variants.length} asset variant(s) (EXIF stripped: ${result.exifStripped ? "yes" : "no"}).`, lineageLabel);
      }
      return chatResponse(await sendChat({
        conversationId,
        messages: [
          ...messages.map(({ role, content }) => ({ role, content })),
          { role: "user", content: prompt },
        ],
        model: !agentName ? selectedModel || undefined : undefined,
        temporary: temporaryChat,
        localOnly: localOnlyActive,
        autoRoute: shouldRoute,
        agentName,
        projectId: options?.projectId ?? projectId,
        sourceArtifactId: options?.sourceArtifactId,
        activeArtifactId: options?.general || options?.sourceArtifactId || currentAttachments.length ? undefined : activeArtifactId,
        referenceUploads: currentAttachments.map(({ filename, dataUrl }) => ({ filename, dataBase64: dataUrl })),
      }, id));
    });
  }
  return { sending, stop, activity, clearActivity: () => setActivity(null), submitPrompt, handleGenerateMoreVariants };
}
