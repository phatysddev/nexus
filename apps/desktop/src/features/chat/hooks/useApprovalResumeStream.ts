import { useCallback, useLayoutEffect, useRef, useState } from "react";
import type { ChatActivityStepEvent } from "../../../types";
import { isTauriRuntime, subscribe } from "../api";

export type ResumeActivityStep = ChatActivityStepEvent & { startedAt?: number };

interface StreamBuffer {
  text: string;
  shown: number;
  frame: number;
}

export function useApprovalResumeStream(
  approvalId: number,
  threadId: string,
  enabled: boolean,
) {
  const [steps, setSteps] = useState<ResumeActivityStep[]>([]);
  const [streamingContent, setStreamingContent] = useState("");
  const bufferRef = useRef<StreamBuffer>({ text: "", shown: 0, frame: 0 });

  const reset = useCallback(() => {
    const buf = bufferRef.current;
    if (buf.frame) cancelAnimationFrame(buf.frame);
    buf.text = "";
    buf.shown = 0;
    buf.frame = 0;
    setSteps([]);
    setStreamingContent("");
  }, []);

  useLayoutEffect(() => {
    if (!enabled || !isTauriRuntime()) return;
    const expectedRequestId = `approval-${approvalId}`;
    const buf = bufferRef.current;

    const matches = (event: { requestId: string; threadId: string }) =>
      event.requestId === expectedRequestId && (!event.threadId || event.threadId === threadId);

    const draw = () => {
      buf.frame = 0;
      const remaining = buf.text.length - buf.shown;
      let end = buf.shown + Math.max(12, Math.ceil(remaining / 3));
      if (document.documentElement.dataset.reduceMotion === "true" || remaining < 24) {
        end = buf.text.length;
      }
      if (end < buf.text.length) {
        const boundary = buf.text.slice(end, end + 12).search(/\s/);
        if (boundary >= 0) end += boundary + 1;
      }
      if (/^[\uDC00-\uDFFF]$/.test(buf.text.charAt(end))) end++;
      buf.shown = Math.min(end, buf.text.length);
      setStreamingContent(buf.text.slice(0, buf.shown));
      if (buf.shown < buf.text.length) {
        buf.frame = requestAnimationFrame(draw);
      }
    };

    const unsubs = [
      subscribe("chat:activity_step", (event) => {
        if (!matches(event)) return;
        const now = performance.now();
        setSteps((prev) => {
          const next = [...prev];
          next[event.index - 1] = {
            ...event,
            startedAt: prev[event.index - 1]?.startedAt ?? now,
          };
          return next;
        });
      }),
      subscribe("chat:stream_delta", (event) => {
        if (!matches(event)) return;
        buf.text += event.delta;
        if (document.documentElement.dataset.reduceMotion === "true") draw();
        else if (!buf.frame) buf.frame = requestAnimationFrame(draw);
      }),
    ];

    return () => {
      unsubs.forEach((unsub) => unsub());
      if (buf.frame) cancelAnimationFrame(buf.frame);
      buf.frame = 0;
    };
  }, [approvalId, threadId, enabled]);

  return { steps, streamingContent, reset };
}
