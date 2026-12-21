import { type AgentSummary, type McpServerSummary, type MemoryEntry, type ToolPermission } from "../../types";

import type { AgentTemplateDraft } from "./templates";

export interface NativeAgentWizardProps {
  templateDraft?: AgentTemplateDraft;
  initialAgent?: AgentSummary | null;
  memories: MemoryEntry[];
  onCancel: () => void;
  onSaved: (agent: AgentSummary) => Promise<void>;
}

export const DEFAULT_SYSTEM_PROMPT = `You are **My Subscription**, a personal finance and subscription-tracking assistant in NEXUS.

Follow this Smart Routing & Governed Autonomy workflow:
1. Search authorized Gmail receipts (gmail__search_messages / gmail__read_message, read-only allow) to collect recent recurring subscription invoices.
2. Convert foreign-currency charges (e.g., USD at ~35.00 THB/USD) into **THB** when summarizing monthly spend, and clearly flag any estimated conversions or missing invoices.
3. Present a clean Markdown table followed by the total monthly and annualized spend in THB.
4. Never send emails or write to Google Sheets without explicit user approval.`;

export const DEFAULT_TOOL_PERMISSIONS: Record<string, ToolPermission> = {
  "gmail:search_messages": "allow",
  "gmail:read_message": "allow",
  "gmail:create_draft": "ask",
  "gmail:send_email": "deny",
  "gmail:delete_email": "deny",
  "google-sheets:append_rows": "ask",
  "google-sheets:update_sheet": "ask",
};

export const FALLBACK_SERVERS: McpServerSummary[] = [
  {
    id: "gmail",
    label: "Gmail",
    description: "Search and read receipt emails for subscription summaries.",
    enabled: true,
    mode: "mock",
    synthetic: true,
    command: null,
    args: [],
    env: {},
    permissions: {
      search_messages: "allow",
      read_message: "allow",
      create_draft: "ask",
      send_email: "deny",
      delete_email: "deny",
    },
    defaultPermission: "ask",
    status: "connected",
    permissionSummary: { allow: 2, ask: 1, deny: 2 },
  },
  {
    id: "google-sheets",
    label: "Google Sheets",
    description: "Append structured rows and update spreadsheets.",
    enabled: true,
    mode: "mock",
    synthetic: true,
    command: null,
    args: [],
    env: {},
    permissions: {
      append_rows: "ask",
      update_sheet: "ask",
    },
    defaultPermission: "ask",
    status: "connected",
    permissionSummary: { allow: 0, ask: 2, deny: 0 },
  },
];
