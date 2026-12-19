import { type SettingsSection } from "../../app/routes";
import { type BudgetStatus, type PreferencesConfig, type ProvidersStatus } from "../../types";

export interface SettingsLayoutProps {
  activeSection: SettingsSection;
  onSelectSection: (section: SettingsSection) => void;
  coreVersion?: string | null;
  budget: BudgetStatus[];
  providersStatus: ProvidersStatus | null;
  onRefreshTelemetry: () => Promise<void>;
  preferences?: PreferencesConfig;
  onPreferencesUpdated?: (next: PreferencesConfig) => void;
}

export const PROVIDER_DISPLAY: Record<string, string> = {
  openai: "OpenAI",
  gemini: "Google Gemini AI Studio",
  anthropic: "Anthropic",
  ollama: "Ollama (Local)",
};
