import { useLayoutEffect, useRef, useState } from "react";
import { ArrowUp, Play, Square, Plus, X } from "lucide-react";
import type { ChatModel } from "../hooks/useChat";

export function Composer({
  model,
  placeholder = "Send a message...",
}: {
  model: ChatModel;
  placeholder?: string;
}) {
  const fileInputRef = useRef<HTMLInputElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const [mention, setMention] = useState<{ start: number; end: number; query: string } | null>(null);
  const [mentionIndex, setMentionIndex] = useState(0);
  const [multiline, setMultiline] = useState(false);
  const {
    setDraft, draft, attachedImages, handleAttachFiles, handleRemoveAttachment,
    sending, enabledAgents, submitPrompt, handleKeyDown,
  } = model;
  const matches = mention
    ? enabledAgents.filter((agent) => agent.name.toLowerCase().includes(mention.query.toLowerCase()))
    : [];
  const hasVariantRef = attachedImages.some((img) => img.variantReference);
  const canSend = Boolean(draft.trim()) || (attachedImages.length > 0 && !hasVariantRef);

  const canResume = !sending && !draft.trim() && attachedImages.length === 0 && Boolean(model.resumableMessage);

  useLayoutEffect(() => {
    const input = textareaRef.current;
    if (!input) return;
    function resize() {
      if (!input) return;
      input.style.height = "auto";
      const styles = getComputedStyle(input);
      const lineHeight = parseFloat(styles.lineHeight);
      const padding = parseFloat(styles.paddingTop) + parseFloat(styles.paddingBottom);
      setMultiline(input.scrollHeight > lineHeight + padding + 1);
      input.style.height = `${Math.min(input.scrollHeight, 160)}px`;
    }
    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(input);
    return () => observer.disconnect();
  }, [draft]);

  function updateMention(value: string, cursor: number) {
    const before = value.slice(0, cursor);
    const match = /(?:^|\s)@([a-zA-Z0-9_-]*)$/.exec(before);
    setMention(match ? { start: cursor - match[1].length - 1, end: cursor, query: match[1] } : null);
    setMentionIndex(0);
  }

  function selectMention(name: string) {
    if (!mention) return;
    const next = `${draft.slice(0, mention.start)}@${name} ${draft.slice(mention.end)}`;
    const cursor = mention.start + name.length + 2;
    setDraft(next);
    setMention(null);
    requestAnimationFrame(() => {
      textareaRef.current?.focus();
      textareaRef.current?.setSelectionRange(cursor, cursor);
    });
  }

  return (
    <div className="shrink-0 bg-canvas px-6 pb-5 pt-2">
      <div className="relative mx-auto max-w-3xl">
        {mention && (matches.length > 0 || enabledAgents.length === 0) && (
          <div id="agent-mentions" role="listbox" aria-label="Mention an agent"
            className="popover-surface absolute bottom-full left-0 z-10 mb-2 max-h-48 w-64 max-w-full overflow-y-auto rounded-xl border border-border-subtle p-1">
            {matches.length > 0 ? matches.map((agent, index) => (
              <button key={agent.name} id={`mention-${index}`} role="option" aria-selected={index === mentionIndex}
                type="button" onMouseDown={(event) => event.preventDefault()}
                onClick={() => selectMention(agent.name)}
                className={`block w-full rounded-lg px-3 py-2 text-left text-xs transition-colors ${index === mentionIndex ? "bg-mint-bg text-primary" : "text-secondary hover:bg-surface-elevated hover:text-primary"}`}>
                @{agent.name} <span className="capitalize text-muted">· {agent.archetype}</span>
              </button>
            )) : (
              <div role="status" className="px-3 py-2 text-xs text-muted">
                No agents created yet
              </div>
            )}
          </div>
        )}
        {attachedImages.length > 0 && (
          <div className="mb-2 flex flex-wrap gap-2">
            {attachedImages.map((img) => (
              <div key={img.id} className="flex items-center gap-2 rounded-lg border border-border-subtle bg-canvas py-1 pl-1 pr-2 text-xs">
                <img src={img.previewUrl ?? img.dataUrl} alt={img.filename} className="h-7 w-7 rounded object-cover" />
                <span className="max-w-[140px] truncate font-mono text-[11px] text-primary">{img.filename}</span>
                <button type="button" onClick={() => handleRemoveAttachment(img.id)}
                  aria-label={`Remove ${img.filename}`} className="rounded p-0.5 text-muted hover:text-danger">
                  <X className="h-3 w-3" strokeWidth={1.75} />
                </button>
              </div>
            ))}
          </div>
        )}
        <div className={`composer-surface flex min-h-[48px] items-end gap-2 border border-border-subtle bg-surface px-2 py-[7px] transition-[border-radius,border-color,box-shadow] duration-150 ease-tactile focus-within:border-mint/45 ${multiline ? "rounded-2xl" : "rounded-full"}`}>
          <button type="button" disabled={sending} onClick={() => fileInputRef.current?.click()}
            aria-label="Attach file" title="Attach local reference images (PNG, JPEG, WebP) for Asset Variants"
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-secondary transition-all duration-150 ease-tactile hover:bg-surface-elevated hover:text-primary active:scale-95 disabled:opacity-50">
            <Plus className="h-4 w-4" strokeWidth={1.75} />
          </button>
          <input ref={fileInputRef} type="file" accept="image/png,image/jpeg,image/webp" multiple className="hidden"
            onChange={(event) => {
              if (event.target.files) void handleAttachFiles(event.target.files);
              event.target.value = "";
            }} />
        <textarea ref={textareaRef} rows={1} value={draft}
          aria-label="Message NEXUS" aria-autocomplete="list"
          aria-controls={mention && matches.length ? "agent-mentions" : undefined}
          aria-activedescendant={mention && matches.length ? `mention-${Math.min(mentionIndex, matches.length - 1)}` : undefined}
          onChange={(event) => {
            setDraft(event.target.value);
            updateMention(event.target.value, event.target.selectionStart);
          }}
          onClick={(event) => updateMention(event.currentTarget.value, event.currentTarget.selectionStart)}
          onKeyDown={(event) => {
            if (event.nativeEvent.isComposing) return;
            if (mention && event.key === "Escape") {
              event.preventDefault();
              setMention(null);
              return;
            }
            if (mention && matches.length) {
              if (event.key === "ArrowDown" || event.key === "ArrowUp") {
                event.preventDefault();
                setMentionIndex((index) => (index + (event.key === "ArrowDown" ? 1 : matches.length - 1)) % matches.length);
                return;
              }
              if (event.key === "Enter" && !event.shiftKey) {
                event.preventDefault();
                selectMention(matches[Math.min(mentionIndex, matches.length - 1)].name);
                return;
              }
            }
            handleKeyDown(event);
          }}
          disabled={sending} placeholder={placeholder}
          className="my-auto max-h-40 min-w-0 flex-1 resize-none bg-transparent py-1 text-[13px] leading-5 text-primary placeholder:text-muted focus:outline-none disabled:opacity-60" />
          <button type="button" onClick={sending ? model.stop : canResume ? () => void model.resume() : () => void submitPrompt(draft)}
            disabled={!sending && !canSend && !canResume}
            title={canResume ? "Continue from stopped response" : undefined}
            aria-label={sending ? "Stop generating" : canResume ? "Continue response" : "Send message"}
            className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-full transition-all duration-150 ease-tactile disabled:cursor-not-allowed ${sending || canSend || canResume ? "bg-mint text-mint-text shadow-[0_0_12px_var(--accent-mint-glow)] hover:brightness-105 active:scale-95" : "border border-border-subtle bg-surface-recessed text-muted"}`}>
            {sending ? <Square size={13} fill="currentColor" strokeWidth={1.75} /> : canResume ? <Play size={15} strokeWidth={1.75} /> : <ArrowUp className="h-4 w-4" strokeWidth={1.75} />}
          </button>
        </div>
      </div>
    </div>
  );
}
