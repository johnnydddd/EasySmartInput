// WebView2 原生後端雙向通訊橋接層。
// 在 Windows WebView2 中透過 window.chrome.webview.postMessage 與 C++ 殼層及 Rust 引擎通訊；
// 在本機瀏覽器開發預覽時自動啟用無副作用的記憶體模擬後端，方便快速驗證版面與互動。

import type {
  AiModelTier,
  BackupPreview,
  InputPreferences,
  SettingsState,
  UpdateCheckResult,
  UserPhrase,
} from './types';

interface WebView2Host {
  postMessage: (message: string) => void;
  addEventListener: (event: 'message', listener: (ev: { data: unknown }) => void) => void;
  removeEventListener: (event: 'message', listener: (ev: { data: unknown }) => void) => void;
}

declare global {
  interface Window {
    chrome?: {
      webview?: WebView2Host;
    };
  }
}

export interface PushEvent {
  event: 'theme' | 'ai_progress' | 'state_changed';
  payload: Record<string, unknown>;
}

type PendingCall = {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
};

let nextRequestId = 1;
const pending = new Map<number, PendingCall>();
const listeners = new Set<(ev: PushEvent) => void>();
let boundWebView = false;

function ensureWebViewListener(): void {
  const host = window.chrome?.webview;
  if (!host || boundWebView) return;
  boundWebView = true;
  host.addEventListener('message', (raw) => {
    const data = typeof raw.data === 'string' ? JSON.parse(raw.data) : raw.data;
    if (!data || typeof data !== 'object') return;
    const record = data as Record<string, unknown>;
    if (typeof record.id === 'number') {
      const call = pending.get(record.id);
      if (!call) return;
      pending.delete(record.id);
      if (record.ok === false) {
        call.reject(new Error(String(record.error ?? '操作失敗')));
      } else {
        call.resolve(record.result);
      }
      return;
    }
    if (typeof record.event === 'string') {
      const push: PushEvent = {
        event: record.event as PushEvent['event'],
        payload: (record.payload as Record<string, unknown>) ?? {},
      };
      listeners.forEach((fn) => fn(push));
    }
  });
}

export function subscribePushEvents(handler: (ev: PushEvent) => void): () => void {
  ensureWebViewListener();
  listeners.add(handler);
  return () => listeners.delete(handler);
}

// 開發預覽用模擬狀態
let mockState: SettingsState = {
  version: '0.5.36',
  build: 96,
  preferences: {
    punctuation_width: 'smart',
    emoji_enabled: true,
    software_terms: true,
    finance_terms: false,
    medical_terms: false,
    legal_terms: false,
    additional_domains: 0,
    snippets_enabled: true,
    ai_candidate_ranking_enabled: false,
    ai_model_tier: 'standard',
    ai_execution_provider: 'auto',
    show_ai_hint: true,
    show_mode_hint: true,
    remember_mode_per_app: true,
    mode_hint_duration_ms: 1200,
    candidate_font_size: 15,
    candidate_page_size: 8,
    candidate_orientation: 'vertical',
    windows_mode_toggle_key: 'shift_tap',
    windows_shortcuts: {
      toggle_input_mode: null,
      toggle_punctuation_width: null,
      open_settings: null,
      toggle_snippets: null,
    },
  },
  active_domains: [0],
  domains_catalog: [
    { id: 0, name: '軟體開發', examples: '部署、快取、執行緒', count: 120993 },
    { id: 1, name: '金融投資', examples: '股利、殖利率、本益比', count: 7162 },
    { id: 2, name: '醫療', examples: '病歷、心率、胰島素', count: 35015 },
    { id: 20, name: '一般常用詞', examples: '路上小心、超商取貨、無糖去冰', count: 634 },
  ],
  snippets: [{ trigger: 'apiurl', expansion: 'https://api.example.com/' }],
  user_phrases: [{ text: '酷音', reading: 'ㄎㄨˋ ㄧㄣ' }],
  english_terms: ['TypeScript', 'Node.js'],
  pinned_candidates: [{ text: '再', reading: '94' }],
  ai: {
    has_runtime: true,
    standard: { state: 'not_installed', progress: 0, active_provider: 'CPU' },
    advanced: { state: 'not_installed', progress: 0, active_provider: 'CPU' },
  },
};

function handleMock(method: string, params?: Record<string, unknown>): unknown {
  switch (method) {
    case 'get_state':
      return structuredClone(mockState);
    case 'update_preferences': {
      const prefs = params?.preferences as InputPreferences;
      mockState = { ...mockState, preferences: prefs };
      return structuredClone(mockState);
    }
    case 'validate_user_phrase':
      return { error: null };
    case 'suggest_user_phrase_reading': {
      const text = String(params?.text ?? '');
      const mockReadings: Record<string, string> = {
        酷音: 'ㄎㄨˋ ㄧㄣ',
        銀行: 'ㄧㄣˊ ㄏㄤˊ',
      };
      return { suggested_reading: mockReadings[text] ?? null };
    }
    case 'upsert_snippet': {
      const trigger = String(params?.trigger ?? '');
      const expansion = String(params?.expansion ?? '');
      const list = mockState.snippets.filter((s) => s.trigger !== trigger);
      list.push({ trigger, expansion });
      mockState = { ...mockState, snippets: list };
      return structuredClone(mockState);
    }
    case 'remove_snippet': {
      const trigger = String(params?.trigger ?? '');
      mockState = { ...mockState, snippets: mockState.snippets.filter((s) => s.trigger !== trigger) };
      return structuredClone(mockState);
    }
    case 'upsert_user_phrase':
    case 'replace_user_phrase': {
      const reading = String(params?.reading ?? '');
      const text = String(params?.text ?? '');
      const prev = params?.previous as UserPhrase | undefined;
      const list = mockState.user_phrases.filter(
        (p) => !(prev && p.reading === prev.reading && p.text === prev.text) && !(p.reading === reading && p.text === text)
      );
      list.push({ reading, text });
      mockState = { ...mockState, user_phrases: list };
      return structuredClone(mockState);
    }
    case 'remove_user_phrase': {
      const reading = String(params?.reading ?? '');
      const text = String(params?.text ?? '');
      mockState = {
        ...mockState,
        user_phrases: mockState.user_phrases.filter((p) => !(p.reading === reading && p.text === text)),
      };
      return structuredClone(mockState);
    }
    case 'add_english_term': {
      const term = String(params?.term ?? '').trim();
      if (term && !mockState.english_terms.includes(term)) {
        mockState = { ...mockState, english_terms: [...mockState.english_terms, term] };
      }
      return structuredClone(mockState);
    }
    case 'remove_english_term': {
      const term = String(params?.term ?? '');
      mockState = { ...mockState, english_terms: mockState.english_terms.filter((t) => t !== term) };
      return structuredClone(mockState);
    }
    case 'unpin_candidate': {
      const reading = String(params?.reading ?? '');
      const text = String(params?.text ?? '');
      mockState = {
        ...mockState,
        pinned_candidates: mockState.pinned_candidates.filter((p) => !(p.reading === reading && p.text === text)),
      };
      return structuredClone(mockState);
    }
    case 'check_update':
      return { status: 'up_to_date', message: `目前已是最新版本 v${mockState.version}` } satisfies UpdateCheckResult;
    default:
      return structuredClone(mockState);
  }
}

export async function invoke<T = unknown>(method: string, params?: Record<string, unknown>): Promise<T> {
  const host = window.chrome?.webview;
  if (!host) {
    return handleMock(method, params) as T;
  }
  ensureWebViewListener();
  const id = nextRequestId++;
  return new Promise<T>((resolve, reject) => {
    pending.set(id, { resolve: resolve as (v: unknown) => void, reject });
    host.postMessage(JSON.stringify({ id, method, params: params ?? {} }));
  });
}

export const api = {
  getState: () => invoke<SettingsState>('get_state'),
  updatePreferences: (preferences: InputPreferences) =>
    invoke<SettingsState>('update_preferences', { preferences }),
  upsertSnippet: (trigger: string, expansion: string) =>
    invoke<SettingsState>('upsert_snippet', { trigger, expansion }),
  removeSnippet: (trigger: string) => invoke<SettingsState>('remove_snippet', { trigger }),
  validateUserPhrase: (reading: string, text: string) =>
    invoke<{ error: string | null }>('validate_user_phrase', { reading, text }),
  suggestUserPhraseReading: (text: string) =>
    invoke<{ suggested_reading: string | null }>('suggest_user_phrase_reading', { text }),
  upsertUserPhrase: (reading: string, text: string, previous?: UserPhrase | null) =>
    invoke<SettingsState>(previous ? 'replace_user_phrase' : 'upsert_user_phrase', {
      reading,
      text,
      previous: previous ?? undefined,
    }),
  removeUserPhrase: (reading: string, text: string) =>
    invoke<SettingsState>('remove_user_phrase', { reading, text }),
  addEnglishTerm: (term: string) => invoke<SettingsState>('add_english_term', { term }),
  removeEnglishTerm: (term: string) => invoke<SettingsState>('remove_english_term', { term }),
  unpinCandidate: (reading: string, text: string) =>
    invoke<SettingsState>('unpin_candidate', { reading, text }),
  exportBackup: () => invoke<{ cancelled?: boolean; path?: string }>('export_backup'),
  pickAndPreviewBackup: () => invoke<BackupPreview | null>('pick_and_preview_backup'),
  confirmImportBackup: (path: string) => invoke<SettingsState>('confirm_import_backup', { path }),
  downloadAiModel: (tier: AiModelTier) => invoke<SettingsState>('download_ai_model', { tier }),
  importAiModelArchive: (tier: AiModelTier) => invoke<SettingsState>('import_ai_model', { tier }),
  cancelAiDownload: (tier: AiModelTier) => invoke<SettingsState>('cancel_ai_download', { tier }),
  removeAiModel: (tier: AiModelTier) => invoke<SettingsState>('remove_ai_model', { tier }),
  checkUpdate: () => invoke<UpdateCheckResult>('check_update'),
  openExternalUrl: (url: string) => invoke<void>('open_external_url', { url }),
};
