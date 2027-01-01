import { useLiveChat } from "./useLiveChat";
import { useRef, useState, type Dispatch, type SetStateAction } from "react";
import { redactSecrets } from "../../../lib/redact";
import type { ChatOutput, GenerateVariantsOutput, UserMessageAttachment } from "../../../types";
import { generateAssetVariants, isTauriRuntime, resumeChatMessage, sendChat } from "../api";
import { newId, type AttachedImage, type ChatRunActivity, type UiMessage, type UiUserAttachment } from "../chat";
import { safeAttachmentBasename, toSafeAttachmentPreviewSrc } from "../components/imageShowcaseUtils";

interface ChatRequests {
  conversationId: string;
  projectId?: string;
  activeArtifactId?: string;
  messages: UiMessage[];
  setMessages: Dispatch<SetStateAction<UiMessage[]>>;
  clearDraftForSend: () => Promise<void> | null;
  restoreDraft: (value: string) => void;
  attachedImages: AttachedImage[];
  setAttachedImages: (images: AttachedImage[]) => void;
  revokeBlobUrl: (url?: string | null) => void;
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
  persistedMessageId?: string;
  userAttachments?: UserMessageAttachment[];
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
    userAttachments: result.userAttachments,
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
    completionStatus: result.completionStatus,
    persistedMessageId: result.messageId,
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
    userAttachments: result.userAttachments,
  };
}

export function useChatRequests({
  conversationId, projectId, activeArtifactId, messages, setMessages, clearDraftForSend, restoreDraft, attachedImages, setAttachedImages,
  revokeBlobUrl, selectedAgent, selectedModel, autoRoute, temporaryChat, localOnlyActive, setError, onAfterSend,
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
    reconcile?: {
      userMessageId: string;
      optimisticAttachments?: UiUserAttachment[];
      optimisticBlobUrls: string[];
      pendingDraftSave: Promise<void> | null;
      restoreComposer: () => void;
    },
    continuation?: UiMessage,
  ) {
    const run = {
      id: newId(), startedAt: performance.now(), kind, requestedAgent,
      continuationMessageId: continuation?.id,
      streamingContent: continuation?.content,
    };
    const prefix = continuation?.content ?? "";
    const stream: NonNullable<typeof active.current> = {
      id: run.id, thread: conversationId, text: prefix, shown: prefix.length,
      frame: 0, timer: 0, stopped: false, dispatched: false, messageId: continuation?.id,
    };
    active.current = stream;
    requestInFlight.current = true;
    setSending(true);
    setActivity(run);
    setError(null);
    onTurnStarted?.();
    try {
      if (reconcile?.pendingDraftSave) {
        await reconcile.pendingDraftSave;
        if (active.current !== stream) return;
        if (stream.stopped) {
          setMessages(previous => previous.filter(message => message.id !== reconcile.userMessageId));
          reconcile.restoreComposer();
          setActivity(null);
          return;
        }
      }
      stream.dispatched = true;
      const { persistedThreadId, persistedMessageId, userAttachments, ...response } = await request(run.id);
      if (active.current !== stream) return;
      const shouldReconcile =
        !temporaryChat &&
        Boolean(reconcile) &&
        Array.isArray(userAttachments) &&
        userAttachments.length > 0;
      const reconciledAttachments: UiUserAttachment[] | undefined = shouldReconcile && userAttachments
        ? userAttachments.map((att, idx) => ({
            id: att.artifactId || `att-${idx}`,
            artifactId: att.artifactId,
            filename: safeAttachmentBasename(att.filename),
            mimeType: att.mimeType,
            width: att.width && att.width > 0 ? att.width : undefined,
            height: att.height && att.height > 0 ? att.height : undefined,
            previewSrc:
              toSafeAttachmentPreviewSrc(att.imageDataUrl) ??
              reconcile?.optimisticAttachments?.[idx]?.previewSrc ??
              null,
          }))
        : undefined;
      if (reconciledAttachments && reconcile) {
        const retainedUrls = new Set(
          reconciledAttachments
            .map((item) => item.previewSrc)
            .filter((url): url is string => Boolean(url && url.startsWith("blob:"))),
        );
        for (const blobUrl of reconcile.optimisticBlobUrls) {
          if (!retainedUrls.has(blobUrl)) {
            revokeBlobUrl(blobUrl);
          }
        }
      }
      setMessages((previous) => {
        const updated = reconciledAttachments && reconcile
          ? previous.map((msg) =>
              msg.id === reconcile.userMessageId
                ? { ...msg, attachments: reconciledAttachments }
                : msg,
            )
          : previous;
        if (continuation) {
          return updated.map(message => message.id === continuation.id
            ? { ...message, ...response } : message);
        }
        if (response.completionStatus === "stopped" && !response.content.trim()) return updated;
        return [...updated, {
          ...response, id: persistedMessageId ?? run.id, role: "assistant",
          sourcePrompt: prompt, createdAt: Date.now(),
        }];
      });
      const stopNotice = response.completionStatus === "stopped" && !response.content.trim() &&
        response.statusMessage !== "Stopped" ? response.statusMessage : undefined;
      setActivity(stopNotice ? { ...run, stopNotice } : null);
      onTurnCompleted?.(persistedThreadId);
      void onAfterSend().catch(error => {
        if (active.current === stream) setError(redactSecrets(String(error)));
      });
    } catch (error) {
      if (active.current !== stream) return;
      if (stream.stopped || /emergency[_ -]stop|chat stopped/i.test(String(error))) {
        if (continuation) {
          setMessages(prev => prev.map(message => message.id === continuation.id
            ? { ...message, content: stream.text, completionStatus: "stopped", statusMessage: "Stopped" }
            : message));
        } else if (stream.text.trim()) {
          setMessages(prev => [...prev, { id: run.id, role: "assistant", content: stream.text,
            statusMessage: "Stopped", createdAt: Date.now() }]);
        }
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
    const currentAttachments = options ? [] : attachedImages;
    const withVariantReferences = currentAttachments.some((image) => image.variantReference);
    if (requestInFlight.current) return;
    if (!prompt && (currentAttachments.length === 0 || withVariantReferences)) return;
    if (!isTauriRuntime()) {
      setError("Tauri backend is not attached in standalone browser preview.");
      return;
    }

    const agentName = options?.general ? undefined : options?.agent ?? selectedAgent;
    const shouldRoute = !options?.general && autoRoute;
    const userMessageId = newId();
    const optimisticAttachments: UiUserAttachment[] | undefined =
      currentAttachments.length > 0
        ? currentAttachments.map((img) => ({
            id: img.id,
            artifactId: img.artifactId,
            filename: safeAttachmentBasename(img.filename),
            previewSrc: toSafeAttachmentPreviewSrc(img.previewUrl ?? img.dataUrl),
          }))
        : undefined;
    const optimisticBlobUrls = currentAttachments
      .map((img) => img.previewUrl)
      .filter((url): url is string => Boolean(url && url.startsWith("blob:")));
    const pendingDraftSave = clearDraftForSend();
    if (!options) setAttachedImages([]);
    setMessages((previous) => [...previous, {
      id: userMessageId,
      createdAt: Date.now(),
      role: "user",
      content: prompt,
      agent: agentName,
      attachments: optimisticAttachments,
    }]);

    await runTurn(
      prompt,
      withVariantReferences ? "variants" : shouldRoute ? "route" : "reply",
      agentName,
      async (id) => {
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
      },
      {
        userMessageId, optimisticAttachments, optimisticBlobUrls, pendingDraftSave,
        restoreComposer: () => {
          restoreDraft(rawPrompt);
          if (!options) setAttachedImages(currentAttachments);
        },
      },
    );
  }
  const last = messages[messages.length - 1];
  const resumableMessage = !sending && last?.role === "assistant" && last.completionStatus === "stopped"
    ? last : null;
  async function resume() {
    if (!resumableMessage || requestInFlight.current || !isTauriRuntime() || attachedImages.length) return;
    await runTurn(resumableMessage.sourcePrompt ?? "", "reply", undefined, async (id) =>
      chatResponse(await resumeChatMessage({
        conversationId,
        continueFromMessageId: resumableMessage.id,
        messages: temporaryChat ? messages.map(({ role, content }) => ({ role, content })) : [],
        model: resumableMessage.model,
        temporary: temporaryChat,
        localOnly: localOnlyActive,
        projectId,
      }, id)), undefined, resumableMessage);
  }

  return { sending, resumableMessage, resume, stop, activity, clearActivity: () => setActivity(null), submitPrompt, handleGenerateMoreVariants };
}
