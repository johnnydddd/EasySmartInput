// 對應 Rust crates/easysmartinput-core/src/settings.rs 與 model.rs 的強型別契約。

export type PunctuationWidth = 'half' | 'full' | 'smart';
export type CandidateOrientation = 'vertical' | 'horizontal';
export type AiModelTier = 'standard' | 'advanced';
export type AiExecutionProvider = 'auto' | 'directml' | 'cpu';
export type WindowsModeToggleKey = 'shift_tap' | 'caps_lock' | 'both' | 'disabled';

export interface WindowsShortcutBinding {
  vk: number;
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
}

export interface WindowsShortcutPreferences {
  toggle_input_mode: WindowsShortcutBinding | null;
  toggle_punctuation_width: WindowsShortcutBinding | null;
  open_settings: WindowsShortcutBinding | null;
  toggle_snippets: WindowsShortcutBinding | null;
}

export interface InputPreferences {
  punctuation_width: PunctuationWidth;
  emoji_enabled: boolean;
  software_terms: boolean;
  finance_terms: boolean;
  medical_terms: boolean;
  legal_terms: boolean;
  additional_domains: number;
  snippets_enabled: boolean;
  ai_candidate_ranking_enabled: boolean;
  ai_model_tier: AiModelTier;
  ai_execution_provider: AiExecutionProvider;
  show_ai_hint: boolean;
  show_mode_hint: boolean;
  remember_mode_per_app: boolean;
  mode_hint_duration_ms: number;
  candidate_font_size: number;
  candidate_page_size: number;
  candidate_orientation: CandidateOrientation;
  windows_mode_toggle_key: WindowsModeToggleKey;
  windows_shortcuts: WindowsShortcutPreferences;
}

export interface DomainPack {
  id: number;
  name: string;
  examples: string;
  count: number;
}

export interface TextSnippet {
  trigger: string;
  expansion: string;
}

export interface UserPhrase {
  reading: string;
  text: string;
}

export interface PinnedCandidate {
  reading: string;
  text: string;
}

export type AiModelState =
  | 'not_installed'
  | 'downloading'
  | 'verifying'
  | 'installed'
  | 'failed';

export interface AiTierStatus {
  state: AiModelState;
  progress: number;
  active_provider: string;
  error?: string;
}

export interface AiStatusSnapshot {
  has_runtime: boolean;
  standard: AiTierStatus;
  advanced: AiTierStatus;
}

export interface BackupPreview {
  path: string;
  user_phrases: number;
  english_terms: number;
  snippets: number;
  pinned_candidates: number;
}

export interface UpdateCheckResult {
  status: 'idle' | 'checking' | 'up_to_date' | 'available' | 'error';
  latest_version?: string;
  release_url?: string;
  message: string;
}

export interface SettingsState {
  version: string;
  build: number;
  preferences: InputPreferences;
  active_domains: number[];
  domains_catalog: DomainPack[];
  snippets: TextSnippet[];
  user_phrases: UserPhrase[];
  english_terms: string[];
  pinned_candidates: PinnedCandidate[];
  ai: AiStatusSnapshot;
  error?: string | null;
}

export type SectionId =
  | 'general'
  | 'candidates'
  | 'intelligence'
  | 'punctuation'
  | 'domains'
  | 'snippets'
  | 'chinese'
  | 'english'
  | 'backup'
  | 'about';
