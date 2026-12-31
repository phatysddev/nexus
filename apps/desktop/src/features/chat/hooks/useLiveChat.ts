import { useLayoutEffect, useRef, useState } from "react";
import type { ChatRunActivity } from "../chat";
import { isTauriRuntime, stopChat, subscribe } from "../api";

interface Stream {
  id: string;
  thread: string;
  text: string;
  shown: number;
  frame: number;
  stopped: boolean;
}

export function useLiveChat(thread: string, setError: (message: string) => void) {
  const active = useRef<Stream | null>(null);
  const [activity, setActivity] = useState<ChatRunActivity | null>(null);

  function dispose(stream: Stream) {
    cancelAnimationFrame(stream.frame);
    if (active.current === stream) active.current = null;
  }

  function stop() {
    const stream = active.current;
    if (!stream || stream.stopped) return;
    stream.stopped = true;
    void stopChat(stream.id, stream.thread).catch(error => {
      stream.stopped = false;
      if (active.current === stream) setError(String(error));
    });
  }

  useLayoutEffect(() => {
    if (!isTauriRuntime()) return;
    setActivity(null);
    function match(e: { requestId: string; threadId: string }) {
      const s = active.current;
      return s && !s.stopped && s.id === e.requestId && s.thread === e.threadId && thread === e.threadId ? s : null;
    }
    function patch(s: Stream, fn: (cur: ChatRunActivity) => ChatRunActivity) {
      setActivity(cur => cur?.id === s.id && !cur.failure ? fn(cur) : cur);
    }
    function draw(s: Stream) {
      s.frame = 0;
      if (s !== active.current) return;
      const remaining = s.text.length - s.shown;
      let end = s.shown + Math.max(12, Math.ceil(remaining / 3));
      if (document.documentElement.dataset.reduceMotion === "true" || remaining < 24) end = s.text.length;
      if (end < s.text.length) {
        const boundary = s.text.slice(end, end + 12).search(/\s/);
        if (boundary >= 0) end += boundary + 1;
      }
      if (/^[\uDC00-\uDFFF]$/.test(s.text.charAt(end))) end++;
      s.shown = Math.min(end, s.text.length);
      const streamingContent = s.text.slice(0, s.shown);
      patch(s, cur => ({ ...cur, streamingContent }));
      if (s.shown < s.text.length) s.frame = requestAnimationFrame(() => draw(s));
    }
    const unsubs = [
      subscribe("chat:agent_routed", e => {
        const s = match(e);
        if (s) patch(s, cur => ({ ...cur, routingDecision: e.routingDecision }));
      }),
      subscribe("chat:stream_delta", e => {
        const s = match(e);
        if (!s) return;
        s.text += e.delta;
        if (document.documentElement.dataset.reduceMotion === "true") draw(s);
        else if (!s.frame) s.frame = requestAnimationFrame(() => draw(s));
      }),
      subscribe("chat:activity_step", e => {
        const s = match(e);
        if (!s) return;
        const now = performance.now();
        patch(s, cur => {
          const steps = [...(cur.steps ?? [])];
          steps[e.index - 1] = { ...e, startedAt: steps[e.index - 1]?.startedAt ?? now };
          return { ...cur, steps };
        });
      }),
      subscribe("chat:tool_progress", e => {
        const s = match(e);
        if (s) patch(s, cur => ({ ...cur, toolProgress: e }));
      }),
      subscribe("runtime:emergency_stopped", () => {
        if (active.current) active.current.stopped = true;
      }),
    ];
    return () => {
      unsubs.forEach(fn => fn());
      const stream = active.current;
      if (stream) {
        dispose(stream);
        if (!stream.stopped) void stopChat(stream.id, stream.thread).catch(() => {});
      }
    };
  }, [thread]);

  return { active, activity, setActivity, dispose, stop };
}
