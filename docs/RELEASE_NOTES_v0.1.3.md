# NEXUS v0.1.3

## Before upgrading

**macOS users:** Like v0.1.1 and v0.1.2, this release has no Apple Developer ID signature or notarization. Gatekeeper may warn on a fresh install. Tauri updater packages remain signed with the existing NEXUS updater key.

## Improvements & Fixes

- **Live provider streaming, activity timeline & per-request Stop/Resume:** Live streaming across OpenAI, Gemini, Anthropic, and Ollama with real-time `ChatActivityTimeline`, per-request Stop (`stop_chat`) and Resume (`resume_chat_message`) preserving streamed partial continuations, hardened streamed tool-call validation, and failed activity step surfacing.
- **Multimodal chat vision & persisted image attachments:** Send reference images across providers with Cloud Image Transfer Approval Gate previews, live activity streaming on approval resume, persisted user image attachments with lightbox preview, and `google-drive:list_folder`.
- **Chat UX & output token configuration:** Persistent per-thread composer drafts, optimized streaming Markdown rendering, and configurable `chat.maxOutputTokens` (default `8192`, range `1..=16384`).
- **Personal Brain search, Thai/multilingual support & Gemini improvements:** Updated Gemini default embedding model to `gemini-embedding-001` and improved Gemini tool schema compatibility; embedding vector validation and index-pinned query embeddings; `embedding_policy` change detection and incremental vector backfill after temporary failures; improved spaceless Thai/CJK FTS and calibrated short-query cosine thresholds; honest vector/FTS5 fallback diagnostics in Knowledge; and `availableNotes` hints on zero-match `brain_search` results.
