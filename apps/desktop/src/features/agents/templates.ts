import type { AgentArchetype } from "../../types";

export interface AgentTemplate {
  id: string;
  name: string;
  description: string;
  archetype: AgentArchetype;
  icon: string;
  category: string;
  source: "starter" | "marketplace";
  capabilityIcons: string[];
  safetyPosture: string;
  preset: {
    category: string;
    capabilities: string[];
    routingTags: string[];
    routingExamples: string[];
    antiRoutingExamples: string[];
    systemPrompt: string;
    stylePrompt?: string;
    outputType?: string;
    suggestedTools?: string[];
  };
}

export type AgentTemplateDraft = AgentTemplate["preset"] & {
  name: string;
  icon: string;
  description: string;
};

export const starterTemplates: AgentTemplate[] = [
  {
    id: "image-asset-generator",
    name: "Image & Asset Generator",
    description: "Generate consistent illustrations, icons, sprites, and variants using style prompts and references.",
    archetype: "generative",
    icon: "image",
    category: "Creative",
    source: "starter",
    capabilityIcons: ["image", "sparkles"],
    safetyPosture: "Approval for reference image transfers",
    preset: {
      category: "Creative",
      capabilities: ["Image generation", "Asset variants", "Style references"],
      routingTags: ["illustrations", "sprites", "visual assets"],
      routingExamples: ["Create a coordinated set of inventory icons."],
      antiRoutingExamples: ["Review a pull request for changes to image loading."],
      systemPrompt: "Turn the request into a detailed image prompt. Preserve the palette, silhouette, and composition of approved references across variants. Use only references the user authorizes.",
      stylePrompt: "Consistent palette and lighting, clear silhouettes, and clean edges at the requested size.",
      outputType: "Image Generation",
    },
  },
  {
    id: "subscription-receipt-tracker",
    name: "Subscription & Receipt Tracker",
    description: "Read authorized receipts, detect recurring charges, and summarize monthly expenses with approval-gated exports.",
    archetype: "native",
    icon: "receipt",
    category: "Finance",
    source: "starter",
    capabilityIcons: ["mail", "table"],
    safetyPosture: "Read-only receipt access · approval-gated exports",
    preset: {
      category: "Finance",
      capabilities: ["Receipt analysis", "Recurring charge detection", "Expense summaries"],
      routingTags: ["receipts", "subscriptions", "monthly expenses"],
      routingExamples: ["How much do I spend on recurring subscriptions each month?"],
      antiRoutingExamples: ["Cancel my subscription or send an email on my behalf."],
      systemPrompt: "Analyze authorized receipts and distinguish recurring charges from one-time purchases. Cite receipt sources, label estimates, and ask for approval before exporting data.",
      suggestedTools: ["Gmail", "Google Sheets"],
    },
  },
  {
    id: "codebase-security-auditor",
    name: "Codebase Security Auditor",
    description: "Run read-only security and architecture audits on a linked repository using your local coding agent.",
    archetype: "external",
    icon: "shield",
    category: "Engineering",
    source: "starter",
    capabilityIcons: ["terminal", "shield"],
    safetyPosture: "Read-only workspace",
    preset: {
      category: "Engineering",
      capabilities: ["Static security review", "Architecture review"],
      routingTags: ["security audit", "architecture", "dependency review"],
      routingExamples: ["Review this repository for unsafe defaults and missing authorization checks."],
      antiRoutingExamples: ["Edit the repository and deploy the changes."],
      systemPrompt: "Review the linked repository in read-only mode. Report security and architecture findings with file references, impact, and defensive remediation. Leave files unchanged.",
      suggestedTools: ["Codex", "Claude Code", "Antigravity"],
    },
  },
  {
    id: "research-brain-synthesizer",
    name: "Research & Brain Synthesizer",
    description: "Search your Personal Brain notes and synthesize structured briefs with citations.",
    archetype: "native",
    icon: "book-open",
    category: "Knowledge",
    source: "starter",
    capabilityIcons: ["book-open", "search"],
    safetyPosture: "Read-only access to selected notes",
    preset: {
      category: "Knowledge",
      capabilities: ["Note retrieval", "Research synthesis", "Source citations"],
      routingTags: ["personal brain", "research brief", "note synthesis"],
      routingExamples: ["Summarize my selected notes into a brief with sources."],
      antiRoutingExamples: ["Overwrite my notes with a new summary."],
      systemPrompt: "Synthesize only the authorized Personal Brain notes. Cite note titles or paths, distinguish evidence from inference, and identify gaps or contradictions.",
      suggestedTools: ["Personal Brain"],
    },
  },
  {
    id: "pr-code-reviewer",
    name: "PR & Code Reviewer",
    description: "Review local branches or isolated worktrees for bugs, regressions, and maintainability issues.",
    archetype: "external",
    icon: "git-branch",
    category: "Engineering",
    source: "starter",
    capabilityIcons: ["git-branch", "code"],
    safetyPosture: "Read-only workspace",
    preset: {
      category: "Engineering",
      capabilities: ["Diff review", "Regression review", "Maintainability review"],
      routingTags: ["pull request", "code review", "git diff"],
      routingExamples: ["Review this branch against its base and flag regressions."],
      antiRoutingExamples: ["Push changes or merge the pull request."],
      systemPrompt: "Review the requested diff in the linked branch or worktree without modifying it. List actionable findings by severity with file references and regression scenarios.",
      suggestedTools: ["Git"],
    },
  },
  {
    id: "daily-briefing-schedule-assistant",
    name: "Daily Briefing & Schedule Assistant",
    description: "Combine calendar events and active tasks into a concise morning agenda and follow-up checklist.",
    archetype: "native",
    icon: "calendar",
    category: "Productivity",
    source: "starter",
    capabilityIcons: ["calendar", "check-square"],
    safetyPosture: "Read-only agenda and checklist",
    preset: {
      category: "Productivity",
      capabilities: ["Calendar summaries", "Task prioritization", "Follow-up checklists"],
      routingTags: ["daily briefing", "agenda", "schedule"],
      routingExamples: ["Prepare my morning briefing from today's events and open tasks."],
      antiRoutingExamples: ["Reschedule a meeting and notify the attendees."],
      systemPrompt: "Use authorized events and active tasks to build a brief agenda. Flag conflicts, deadlines, and follow-ups. Leave calendar events and tasks unchanged.",
      suggestedTools: ["Calendar", "Tasks"],
    },
  },
];
