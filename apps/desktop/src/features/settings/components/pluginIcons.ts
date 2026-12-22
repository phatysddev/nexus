import { BookOpen, Calendar, CheckSquare, Clock, FolderOpen, GitBranch, HardDrive, Image as ImageIcon, Mail, Plug, Sheet, Terminal } from "lucide-react";
import { type LocalToolItem } from "../plugins";

export function cloudIcon(id: string) {
  if (id === "gmail") return Mail;
  if (id === "google-sheets") return Sheet;
  if (id === "google-drive") return HardDrive;
  if (id === "google-calendar") return Calendar;
  return Plug;
}

export function localToolIcon(icon: LocalToolItem["icon"]) {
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
