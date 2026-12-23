import { type SettingsSection } from "../../app/routes";
import { type BudgetStatus, type PreferencesConfig, type ProvidersStatus } from "../../types";

export interface SettingsLayoutProps {
  activeSection: SettingsSection;
  onSelectSection: (section: SettingsSection) => void;
  onBackToApp: () => void;
  coreVersion?: string | null;
  budget: BudgetStatus[];
  providersStatus: ProvidersStatus | null;
  onRefreshTelemetry: (savedProviders?: ProvidersStatus) => Promise<void>;
  preferences?: PreferencesConfig;
  onPreferencesUpdated?: (next: PreferencesConfig) => void;
}
