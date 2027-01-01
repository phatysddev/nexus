import { useCallback, useEffect, useRef, useState } from "react";
import { isTauriRuntime, saveChatThreadDraft } from "../api";

export function useChatDraft(reportError: (error: string) => void) {
  const [draft, setDraft] = useState("");
  const thread = useRef<string | null>(null);
  const pending = useRef<{ threadId: string; text: string } | null>(null);
  const timer = useRef<number>(0);
  const writing = useRef<Promise<void> | null>(null);

  const flush = useCallback(() => {
    window.clearTimeout(timer.current);
    const next = pending.current;
    if (!next) return writing.current;
    pending.current = null;
    const save = () => saveChatThreadDraft(next.threadId, next.text.trim() ? next.text : null);
    const request = writing.current ? writing.current.then(save) : save();
    const done = request.catch(error => {
      if (thread.current === next.threadId) reportError(String(error));
    }).finally(() => {
      if (writing.current === done) writing.current = null;
    });
    writing.current = done;
    return done;
  }, [reportError]);

  useEffect(() => {
    window.addEventListener("blur", flush);
    window.addEventListener("beforeunload", flush);
    return () => {
      window.removeEventListener("blur", flush);
      window.removeEventListener("beforeunload", flush);
      void flush();
    };
  }, [flush]);

  const enterThread = useCallback((id: string | null, text = "") => {
    if (id !== thread.current) void flush();
    thread.current = id;
    setDraft(text);
  }, [flush]);

  const bindDraftThread = useCallback((id: string) => {
    thread.current = id;
  }, []);

  const editDraft = useCallback((text: string) => {
    setDraft(text);
    if (!thread.current || !isTauriRuntime()) return;
    pending.current = { threadId: thread.current, text };
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(flush, 400);
  }, [flush]);

  const clearDraftForSend = useCallback(() => {
    window.clearTimeout(timer.current);
    pending.current = null;
    setDraft("");
    // An already dispatched save must finish before Rust commits the user message.
    return writing.current;
  }, []);

  return { draft, editDraft, enterThread, bindDraftThread, clearDraftForSend, flush };
}
