import { useEffect, useState } from 'react';
import {
  AlertCircle,
  BookA,
  BookMarked,
  Brain,
  CheckCircle2,
  HardDrive,
  Info,
  Keyboard,
  Languages,
  Library,
  Pilcrow,
  Type,
  X,
  Zap,
} from 'lucide-react';
import { api, subscribePushEvents } from './bridge';
import { BrandLogo } from './components/Controls';
import { IntelligencePage, PunctuationPage } from './pages/AiPunctuationPages';
import { AboutPage, BackupPage } from './pages/BackupAboutPages';
import {
  ChineseDictionaryPage,
  DomainsPage,
  EnglishDictionaryPage,
  SnippetsPage,
} from './pages/DictionariesPages';
import { CandidatesPage, GeneralPage } from './pages/GeneralCandidatesPages';
import type {
  AiModelTier,
  InputPreferences,
  SectionId,
  SettingsState,
  UpdateCheckResult,
} from './types';

const NAV_ITEMS: { id: SectionId; label: string; icon: React.ComponentType<{ className?: string }> }[] = [
  { id: 'general', label: '一般與快捷鍵', icon: Keyboard },
  { id: 'candidates', label: '候選字', icon: Type },
  { id: 'intelligence', label: '智慧選字', icon: Brain },
  { id: 'punctuation', label: '標點符號', icon: Pilcrow },
  { id: 'domains', label: '專業詞庫', icon: Library },
  { id: 'snippets', label: '快捷片語', icon: Zap },
  { id: 'chinese', label: '中文詞庫', icon: BookMarked },
  { id: 'english', label: '英文詞庫', icon: BookA },
  { id: 'backup', label: '備份與還原', icon: HardDrive },
  { id: 'about', label: '關於', icon: Info },
];

export default function App() {
  const [section, setSection] = useState<SectionId>('general');
  const [state, setState] = useState<SettingsState | null>(null);
  const [banner, setBanner] = useState<{ kind: 'error' | 'notice'; text: string } | null>(null);
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult>({
    status: 'idle',
    message: '點擊「檢查更新」從 GitHub Releases 確認最新版本。',
  });

  // 僅保留頂層單一掛載效果：載入初始資料並訂閱原生主題與 AI 下載進度推送
  useEffect(() => {
    let active = true;
    void api
      .getState()
      .then((initial) => {
        if (active) setState(initial);
      })
      .catch((err: Error) => {
        if (active) setBanner({ kind: 'error', text: err.message });
      });

    const unsubscribe = subscribePushEvents((ev) => {
      if (ev.event === 'theme') {
        const dark = Boolean(ev.payload.dark);
        document.documentElement.dataset.theme = dark ? 'dark' : 'light';
        if (ev.payload.mica) document.documentElement.dataset.mica = 'true';
        if (typeof ev.payload.accent === 'string' && ev.payload.accent) {
          document.documentElement.style.setProperty('--accent', ev.payload.accent);
        }
      } else if (ev.event === 'ai_progress' || ev.event === 'state_changed') {
        void api.getState().then((fresh) => {
          if (active) setState(fresh);
        });
      }
    });

    const preventContext = (e: MouseEvent) => {
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return;
      e.preventDefault();
    };
    window.addEventListener('contextmenu', preventContext);
    return () => {
      active = false;
      unsubscribe();
      window.removeEventListener('contextmenu', preventContext);
    };
  }, []);

  const applyServerState = (next: SettingsState, noticeText?: string) => {
    setState(next);
    if (next.error) {
      setBanner({ kind: 'error', text: next.error });
    } else if (noticeText) {
      setBanner({ kind: 'notice', text: noticeText });
    }
  };

  const patchPreferences = async (patch: Partial<InputPreferences>) => {
    if (!state) return;
    const merged: InputPreferences = { ...state.preferences, ...patch };
    setState({ ...state, preferences: merged });
    try {
      const updated = await api.updatePreferences(merged);
      applyServerState(updated);
    } catch (err) {
      setBanner({ kind: 'error', text: (err as Error).message });
      const fresh = await api.getState().catch(() => null);
      if (fresh) setState(fresh);
    }
  };

  const handleAction = async <T,>(work: () => Promise<T>, onSuccess?: (value: T) => void): Promise<boolean> => {
    try {
      const value = await work();
      onSuccess?.(value);
      return true;
    } catch (err) {
      setBanner({ kind: 'error', text: (err as Error).message });
      return false;
    }
  };

  const enabledDomainsCount = state
    ? state.domains_catalog.filter((pack) => {
        const p = state.preferences;
        if (pack.id === 0) return p.software_terms;
        if (pack.id === 1) return p.finance_terms;
        if (pack.id === 2) return p.medical_terms;
        if (pack.id === 3) return p.legal_terms;
        return (BigInt(p.additional_domains) & (1n << BigInt(pack.id - 4))) !== 0n;
      }).length
    : 0;

  return (
    <div className="flex h-full w-full overflow-hidden">
      {/* 左側 Windows 11 NavigationView 導覽欄 */}
      <aside className="flex w-[224px] shrink-0 flex-col border-r border-[var(--border-card)] bg-[var(--bg-sidebar)] px-2.5 py-4">
        <div className="mb-4 flex items-center gap-2.5 px-2.5">
          <BrandLogo size={28} />
          <div className="min-w-0">
            <div className="truncate text-[14px] font-semibold text-[var(--text-primary)]">
              EasySmartInput
            </div>
            <div className="text-[11px] text-[var(--text-muted)]">
              {state ? `v${state.version}` : '載入中…'}
            </div>
          </div>
        </div>

        <nav className="flex flex-1 flex-col gap-0.5 overflow-y-auto" aria-label="設定分頁">
          {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
            const active = section === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setSection(id)}
                className={[
                  'relative flex h-[36px] w-full cursor-pointer items-center justify-between rounded-[6px] px-3 text-[13.5px] transition-colors',
                  active
                    ? 'bg-[var(--bg-subtle)] font-medium text-[var(--text-primary)]'
                    : 'text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]',
                ].join(' ')}
              >
                {active && (
                  <span className="absolute top-2 bottom-2 left-0 w-[3px] rounded-full bg-[var(--accent)]" />
                )}
                <span className="flex items-center gap-2.5">
                  <Icon className="h-4 w-4 shrink-0" />
                  <span>{label}</span>
                </span>
                {id === 'domains' && enabledDomainsCount > 0 && (
                  <span className="rounded-full bg-[var(--accent-soft)] px-1.5 py-0.5 text-[11px] font-semibold tabular-nums text-[var(--accent)]">
                    {enabledDomainsCount}
                  </span>
                )}
              </button>
            );
          })}
        </nav>

        <div className="mt-2 flex items-center gap-2 px-2.5 pt-2 text-[11px] text-[var(--text-muted)]">
          <Languages className="h-3.5 w-3.5 shrink-0" />
          <span>設定即時生效</span>
        </div>
      </aside>

      {/* 右側主內容區 */}
      <main className="relative flex flex-1 flex-col overflow-hidden">
        <div className="flex-1 overflow-y-auto px-8 py-6">
          <div className="mx-auto max-w-[760px]">
            {!state ? (
              <div className="py-20 text-center text-[13.5px] text-[var(--text-muted)]">
                正在載入 EasySmartInput 設定…
              </div>
            ) : (
              <>
                {section === 'general' && (
                  <GeneralPage
                    preferences={state.preferences}
                    onPatch={patchPreferences}
                    onError={(text) => setBanner({ kind: 'error', text })}
                  />
                )}
                {section === 'candidates' && (
                  <CandidatesPage
                    preferences={state.preferences}
                    pinnedCandidates={state.pinned_candidates}
                    onPatch={patchPreferences}
                    onUnpin={(pin) => {
                      void handleAction(
                        () => api.unpinCandidate(pin.reading, pin.text),
                        (next) => applyServerState(next)
                      );
                    }}
                  />
                )}
                {section === 'intelligence' && (
                  <IntelligencePage
                    preferences={state.preferences}
                    ai={state.ai}
                    onPatch={patchPreferences}
                    onDownload={(tier: AiModelTier) => {
                      void handleAction(
                        () => api.downloadAiModel(tier),
                        (next) => applyServerState(next, '已開始下載模型，完成後會自動驗證並安裝。')
                      );
                    }}
                    onImportArchive={(tier: AiModelTier) => {
                      void handleAction(
                        () => api.importAiModelArchive(tier),
                        (next) => applyServerState(next, '已完成本機模型匯入與驗證。')
                      );
                    }}
                    onCancelDownload={(tier: AiModelTier) => {
                      void handleAction(
                        () => api.cancelAiDownload(tier),
                        (next) => applyServerState(next)
                      );
                    }}
                    onRemoveModel={(tier: AiModelTier) => {
                      void handleAction(
                        () => api.removeAiModel(tier),
                        (next) => applyServerState(next, '已移除本機模型。')
                      );
                    }}
                  />
                )}
                {section === 'punctuation' && (
                  <PunctuationPage preferences={state.preferences} onPatch={patchPreferences} />
                )}
                {section === 'domains' && (
                  <DomainsPage
                    preferences={state.preferences}
                    catalog={state.domains_catalog}
                    onPatch={patchPreferences}
                  />
                )}
                {section === 'snippets' && (
                  <SnippetsPage
                    preferences={state.preferences}
                    snippets={state.snippets}
                    onPatch={patchPreferences}
                    onSave={(trigger, expansion) =>
                      handleAction(
                        () => api.upsertSnippet(trigger, expansion),
                        (next) => applyServerState(next)
                      )
                    }
                    onRemove={(trigger) => {
                      void handleAction(
                        () => api.removeSnippet(trigger),
                        (next) => applyServerState(next)
                      );
                    }}
                  />
                )}
                {section === 'chinese' && (
                  <ChineseDictionaryPage
                    phrases={state.user_phrases}
                    onSuggestReading={async (text) => {
                      try {
                        const res = await api.suggestUserPhraseReading(text);
                        return res.suggested_reading;
                      } catch {
                        return null;
                      }
                    }}
                    onValidate={async (reading, text) => {
                      try {
                        const res = await api.validateUserPhrase(reading, text);
                        return res.error;
                      } catch (err) {
                        return (err as Error).message;
                      }
                    }}
                    onSave={(reading, text, previous) =>
                      handleAction(
                        () => api.upsertUserPhrase(reading, text, previous),
                        (next) => applyServerState(next)
                      )
                    }
                    onRemove={(phrase) => {
                      void handleAction(
                        () => api.removeUserPhrase(phrase.reading, phrase.text),
                        (next) => applyServerState(next)
                      );
                    }}
                  />
                )}
                {section === 'english' && (
                  <EnglishDictionaryPage
                    terms={state.english_terms}
                    onAdd={(term) =>
                      handleAction(
                        () => api.addEnglishTerm(term),
                        (next) => applyServerState(next)
                      )
                    }
                    onRemove={(term) => {
                      void handleAction(
                        () => api.removeEnglishTerm(term),
                        (next) => applyServerState(next)
                      );
                    }}
                  />
                )}
                {section === 'backup' && (
                  <BackupPage
                    state={state}
                    onExport={() => {
                      void handleAction(
                        () => api.exportBackup(),
                        (res) => {
                          if (!res.cancelled) {
                            setBanner({ kind: 'notice', text: '備份已成功匯出。' });
                          }
                        }
                      );
                    }}
                    onPickPreview={async () => {
                      try {
                        return await api.pickAndPreviewBackup();
                      } catch (err) {
                        setBanner({ kind: 'error', text: (err as Error).message });
                        return null;
                      }
                    }}
                    onConfirmImport={async (path) => {
                      await handleAction(
                        () => api.confirmImportBackup(path),
                        (next) => applyServerState(next, '備份已還原並同步套用。')
                      );
                    }}
                  />
                )}
                {section === 'about' && (
                  <AboutPage
                    version={state.version}
                    build={state.build}
                    updateResult={updateResult}
                    onCheckUpdate={async () => {
                      setUpdateResult({ status: 'checking', message: '正在向 GitHub Releases 檢查最新版本…' });
                      try {
                        const result = await api.checkUpdate();
                        setUpdateResult(result);
                      } catch (err) {
                        setUpdateResult({ status: 'error', message: (err as Error).message });
                      }
                    }}
                    onOpenUrl={(url) => void api.openExternalUrl(url)}
                  />
                )}
              </>
            )}
          </div>
        </div>

        {/* 底部非阻斷 InfoBar（取代舊版彈窗 MessageBoxW） */}
        {banner && (
          <div className="border-t border-[var(--border-card)] bg-[var(--bg-card-hover)] px-6 py-2.5">
            <div className="mx-auto flex max-w-[760px] items-center justify-between gap-3 text-[13px]">
              <div className="flex items-center gap-2">
                {banner.kind === 'error' ? (
                  <AlertCircle className="h-4 w-4 shrink-0 text-[var(--danger)]" />
                ) : (
                  <CheckCircle2 className="h-4 w-4 shrink-0 text-[var(--success)]" />
                )}
                <span className={banner.kind === 'error' ? 'text-[var(--danger)]' : 'text-[var(--text-primary)]'}>
                  {banner.text}
                </span>
              </div>
              <button
                type="button"
                onClick={() => setBanner(null)}
                className="cursor-pointer rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-subtle)]"
                aria-label="關閉提示"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
