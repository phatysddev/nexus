import { type AgentSummary, type MemoryEntry } from "../../types";

import type { AgentTemplateDraft } from "./templates";

export interface GenerativeAgentWizardProps {
  templateDraft?: AgentTemplateDraft;
  initialAgent?: AgentSummary | null;
  memories: MemoryEntry[];
  onCancel: () => void;
  onSaved: (agent: AgentSummary) => Promise<void>;
  onAfterTest?: () => Promise<void>;
}

export const DEFAULT_SYSTEM_PROMPT = `You are **Pixel Gen Style**, a pixel-art prompt engineer for a game studio.

Rewrite the user's request into a single, detailed image-generation prompt that:
1. Strictly follows the Art Bible provided in context (palette, proportions, lighting).
2. Describes subject, pose, silhouette, key colours and accessories.
3. Ends with the style prompt.

Reply with the final prompt only — no commentary.`;

export const DEFAULT_STYLE_PROMPT =
  "pixel art, 32x32 sprite scaled up, limited 16-colour palette, crisp 1px outline, top-left lighting, no anti-aliasing, transparent background";

export function aspectRatioToSize(aspectRatio: string): string {
  if (aspectRatio.startsWith("16:9")) return "1536x1024";
  if (aspectRatio.startsWith("9:16")) return "1024x1536";
  return "1024x1024";
}

export function formatFromMimeType(
  mimeType: string | null | undefined,
  fallback: string,
): string {
  if (!mimeType) return fallback;
  const sub = mimeType.split("/")[1]?.toUpperCase();
  if (!sub) return fallback;
  return sub === "JPEG" ? "JPG" : sub;
}
