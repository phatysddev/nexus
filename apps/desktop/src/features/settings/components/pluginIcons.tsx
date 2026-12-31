import {
  Activity,
  BarChart3,
  BookOpen,
  Bot,
  Calendar,
  CheckSquare,
  Clock,
  FileCode2,
  FilePen,
  FilePenLine,
  FileSearch,
  FileText,
  FolderOpen,
  GitBranch,
  HardDrive,
  Image as ImageIcon,
  ListChecks,
  ListPlus,
  Mail,
  Plug,
  Search,
  Sheet,
  ShieldCheck,
  Terminal,
  Wallet,
  Wand2,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import { type LocalToolItem } from "../plugins";

function GmailMark() {
  return (
    <svg viewBox="0 0 24 24" className="h-5 w-5" aria-hidden="true">
      <path
        d="M3 7.5V17a1.5 1.5 0 0 0 1.5 1.5H7v-7.2l5 3.7 5-3.7v7.2h2.5A1.5 1.5 0 0 0 21 17V7.5l-9 6.75L3 7.5Z"
        fill="#EA4335"
      />
      <path d="M3 7.5A1.5 1.5 0 0 1 5.4 6.3L7 7.5v3.8L3 8.3V7.5Z" fill="#C5221F" />
      <path d="M21 7.5a1.5 1.5 0 0 0-2.4-1.2L17 7.5v3.8l4-3V7.5Z" fill="#FBBC04" />
      <path d="M7 18.5H4.5A1.5 1.5 0 0 1 3 17V8.3l4 3v7.2Z" fill="#4285F4" />
      <path d="M17 18.5h2.5A1.5 1.5 0 0 0 21 17V8.3l-4 3v7.2Z" fill="#34A853" />
      <path d="M7 7.5 12 11.25 17 7.5l1.6-1.2A1.5 1.5 0 0 1 21 7.5l-9 6.75L3 7.5a1.5 1.5 0 0 1 2.4-1.2L7 7.5Z" fill="#EA4335" />
    </svg>
  );
}

function CalendarMark() {
  return (
    <svg viewBox="0 0 24 24" className="h-5 w-5" aria-hidden="true">
      <rect x="4" y="4" width="16" height="16" rx="3" fill="#4285F4" />
      <rect x="6.5" y="7" width="11" height="10.5" rx="1.25" fill="#FFFFFF" />
      <path d="M4 16.5V17a3 3 0 0 0 3 3h1v-3.5H4Z" fill="#34A853" />
      <path d="M20 16.5V17a3 3 0 0 1-3 3h-1v-3.5h4Z" fill="#EA4335" />
      <path d="M16 4h1a3 3 0 0 1 3 3v1h-4V4Z" fill="#1967D2" />
      <path d="M16 16.5h4V8h-4v8.5Z" fill="#FBBC04" />
      <text
        x="12"
        y="15.2"
        textAnchor="middle"
        fontSize="8.5"
        fontWeight="700"
        fontFamily="ui-sans-serif, system-ui, sans-serif"
        fill="#1967D2"
      >
        31
      </text>
    </svg>
  );
}

function DriveMark() {
  return (
    <svg viewBox="0 0 24 24" className="h-5 w-5" aria-hidden="true">
      <path d="M8.6 4h6.8l5.1 8.8-3.4 5.9L12 9.9 8.6 4Z" fill="#FBBC04" />
      <path d="M3.5 12.8 8.6 4l3.4 5.9-5.1 8.8-3.4-5.9Z" fill="#34A853" />
      <path d="M6.9 18.7 10.3 12.8h10.2l-3.4 5.9H6.9Z" fill="#4285F4" />
    </svg>
  );
}

function SheetsMark() {
  return (
    <svg viewBox="0 0 24 24" className="h-5 w-5" aria-hidden="true">
      <path
        d="M6.5 3h7.7L19 7.8V19a2 2 0 0 1-2 2H6.5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z"
        fill="#34A853"
      />
      <path d="M14.2 3 19 7.8h-3.8a1 1 0 0 1-1-1V3Z" fill="#188038" />
      <rect x="7.5" y="10.5" width="9" height="7" rx="0.75" fill="#FFFFFF" />
      <path d="M7.5 13h9M7.5 15.3h9M11.2 10.5v7" stroke="#34A853" strokeWidth="1" />
    </svg>
  );
}

export function PluginIcon({
  id,
  size = "md",
}: {
  id: string;
  size?: "sm" | "md";
}) {
  const frameClass =
    size === "sm" ? "h-9 w-9 rounded-lg" : "h-10 w-10 rounded-xl";

  let mark = <Plug className="h-4 w-4 text-secondary" strokeWidth={1.75} />;
  if (id === "gmail") mark = <GmailMark />;
  else if (id === "google-calendar") mark = <CalendarMark />;
  else if (id === "google-drive") mark = <DriveMark />;
  else if (id === "google-sheets") mark = <SheetsMark />;

  return (
    <div
      className={`flex shrink-0 items-center justify-center border border-border-subtle bg-surface-recessed ${frameClass}`}
    >
      {mark}
    </div>
  );
}

export function cloudIcon(id: string) {
  if (id === "gmail") return Mail;
  if (id === "google-sheets") return Sheet;
  if (id === "google-drive") return HardDrive;
  if (id === "google-calendar") return Calendar;
  return Plug;
}

const LOCAL_TOOL_DISPLAY: Record<string, { title: string; Icon: LucideIcon }> = {
  time_now: { title: "Current Time", Icon: Clock },
  brain_search: { title: "Brain Search", Icon: Search },
  brain_read: { title: "Read Brain Note", Icon: FileText },
  tasks_list: { title: "List Tasks", Icon: CheckSquare },
  approvals_list: { title: "List Approvals", Icon: ShieldCheck },
  runtime_status: { title: "Runtime Status", Icon: Activity },
  budget_status: { title: "Budget Status", Icon: Wallet },
  projects_list: { title: "List Projects", Icon: FolderOpen },
  project_read_file: { title: "Read Project File", Icon: FileCode2 },
  project_search_files: { title: "Search Project Files", Icon: FileSearch },
  git_status_diff: { title: "Git Status & Diff", Icon: GitBranch },
  usage_summary: { title: "Usage Summary", Icon: BarChart3 },
  agents_list: { title: "List Agents", Icon: Bot },
  tasks_create: { title: "Create Task", Icon: ListPlus },
  brain_write: { title: "Write Brain Note", Icon: FilePenLine },
  tasks_update: { title: "Update Task", Icon: ListChecks },
  image_generate: { title: "Generate Image", Icon: ImageIcon },
  image_edit: { title: "Edit Image", Icon: Wand2 },
  project_write_file: { title: "Write Project File", Icon: FilePen },
  shell_run: { title: "Run Shell Command", Icon: Terminal },
};

function humanizeToolName(name: string): string {
  return name
    .replace(/_/g, " ")
    .replace(/\b\w/g, (ch) => ch.toUpperCase());
}

export function localToolDisplayInfo(
  name: string,
  fallbackLabel?: string,
): { title: string; Icon: LucideIcon } {
  const mapped = LOCAL_TOOL_DISPLAY[name];
  if (mapped) return mapped;
  const cleanLabel = fallbackLabel?.trim();
  const title =
    cleanLabel && !cleanLabel.includes("_")
      ? cleanLabel
      : humanizeToolName(name);
  return { title, Icon: Wrench };
}

export function localToolIcon(icon: LocalToolItem["icon"]): LucideIcon {
  switch (icon) {
    case "filesystem":
      return FolderOpen;
    case "terminal":
      return Terminal;
    case "git":
      return GitBranch;
    case "image":
      return ImageIcon;
    case "brain":
      return BookOpen;
    case "tasks":
      return CheckSquare;
    case "system":
      return Clock;
  }
}
