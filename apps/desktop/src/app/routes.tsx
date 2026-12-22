import type { LucideIcon } from "lucide-react";
import {
  Activity,
  Bell,
  BookOpen,
  Bot,
  CheckSquare,
  Cpu,
  FolderKanban,
  HardDrive,
  Info,
  LayoutDashboard,
  MessageSquare,
  Plug,
  ShieldAlert,
  ShieldCheck,
  Sliders,
  User,
} from "lucide-react";

export type RouteId =
  | "overview"
  | "chat"
  | "agents"
  | "tasks"
  | "approvals"
  | "projects"
  | "knowledge"
  | "settings";

export type SettingsSection =
  | "profile"
  | "preferences"
  | "notifications"
  | "models"
  | "plugins"
  | "runtime"
  | "privacy"
  | "storage"
  | "about";

export interface NavItem {
  id: RouteId;
  label: string;
  icon: LucideIcon;
}

export interface SettingsNavItem {
  id: SettingsSection;
  label: string;
  description: string;
  icon: LucideIcon;
  keywords?: string[];
}

export interface SettingsGroup {
  label: string;
  items: SettingsNavItem[];
}

export const WORKSPACE_NAV: NavItem[] = [
  { id: "overview", label: "Overview", icon: LayoutDashboard },
  { id: "chat", label: "Chat", icon: MessageSquare },
  { id: "agents", label: "Agents", icon: Bot },
  { id: "tasks", label: "Tasks", icon: CheckSquare },
  { id: "approvals", label: "Approvals", icon: ShieldAlert },
];

export const LIBRARY_NAV: NavItem[] = [
  { id: "projects", label: "Projects", icon: FolderKanban },
  { id: "knowledge", label: "Knowledge", icon: BookOpen },
];

export const SETTINGS_GROUPS: SettingsGroup[] = [
  {
    label: "General",
    items: [
      {
        id: "profile",
        label: "Profile",
        description: "Local identity, timezone, and preferred display currency.",
        icon: User,
        keywords: ["account", "name", "avatar", "timezone", "currency", "locale", "language"],
      },
      {
        id: "preferences",
        label: "Preferences",
        description: "Appearance, chat behavior, and desktop shortcuts.",
        icon: Sliders,
        keywords: ["theme", "dark", "light", "system", "density", "compact", "scale", "motion", "shortcut", "hotkey", "quick bar", "composer"],
      },
      {
        id: "notifications",
        label: "Notifications",
        description: "Proactive desktop alerts, approval pings, and quiet hours.",
        icon: Bell,
        keywords: ["alerts", "desktop", "quiet hours", "sound", "ping", "approval", "task"],
      },
    ],
  },
  {
    label: "AI System",
    items: [
      {
        id: "models",
        label: "Models & Providers",
        description: "Connect AI providers, manage model catalogs, and choose default models.",
        icon: Cpu,
        keywords: ["openai", "gemini", "google", "anthropic", "claude", "ollama", "local", "api key", "auth.json", "budget", "cap", "cost", "routing", "catalog", "fallback", "triage", "image"],
      },
      {
        id: "plugins",
        label: "Plugins & Connections",
        description: "Cloud MCP connections and local tool capabilities.",
        icon: Plug,
        keywords: ["mcp", "gmail", "sheets", "google", "oauth", "tools", "filesystem", "terminal", "git", "stdio", "server"],
      },
      {
        id: "runtime",
        label: "Runtime",
        description: "Local Rust runtime status, bridge port, and adapter health.",
        icon: Activity,
        keywords: ["bridge", "port", "doctor", "logs", "adapter", "codex", "claude code", "antigravity", "sandbox", "docker", "podman", "remote"],
      },
    ],
  },
  {
    label: "Data & Security",
    items: [
      {
        id: "privacy",
        label: "Privacy & Permissions",
        description: "Autonomy policy, action permissions, and emergency controls.",
        icon: ShieldCheck,
        keywords: ["local-only", "local only", "cloud", "autonomy", "approval", "scoped", "audit", "emergency stop", "permissions", "deny", "ask"],
      },
      {
        id: "storage",
        label: "Storage & Backup",
        description: "Plaintext XDG directory, local database, and backups.",
        icon: HardDrive,
        keywords: ["backup", "restore", "export", "cache", "sqlite", "database", "xdg", "folder", "danger", "delete", "wipe", "snapshot"],
      },
    ],
  },
  {
    label: "About",
    items: [
      {
        id: "about",
        label: "About NEXUS",
        description: "Version details, architecture stack, and license info.",
        icon: Info,
        keywords: ["version", "update", "license", "tauri", "rust", "react", "release"],
      },
    ],
  },
];

const ROUTE_META: Record<RouteId, { section: string; label: string }> = {
  overview: { section: "Workspace", label: "Overview" },
  chat: { section: "Workspace", label: "Chat" },
  agents: { section: "Workspace", label: "Agents" },
  tasks: { section: "Workspace", label: "Tasks" },
  approvals: { section: "Workspace", label: "Approvals" },
  projects: { section: "Library", label: "Projects" },
  knowledge: { section: "Library", label: "Knowledge" },
  settings: { section: "Settings", label: "Settings" },
};

export function findSettingsItem(section: SettingsSection): SettingsNavItem {
  for (const group of SETTINGS_GROUPS) {
    const match = group.items.find((item) => item.id === section);
    if (match) return match;
  }
  return SETTINGS_GROUPS[0].items[0];
}

export function getBreadcrumb(
  route: RouteId,
  settingsSection: SettingsSection,
): string[] {
  if (route === "settings") {
    return ["Settings", findSettingsItem(settingsSection).label];
  }
  const meta = ROUTE_META[route];
  return [meta.section, meta.label];
}

export function studioRoute(): { id: string | null } | null {
  const path = window.location.pathname;
  if (path === "/agents/create") return { id: null };
  const edit = /^\/agents\/([a-z0-9-]+)\/edit$/.exec(path);
  return edit ? { id: edit[1] } : null;
}

export function studioPath(id: string | null) {
  return id ? `/agents/${encodeURIComponent(id)}/edit` : "/agents/create";
}
