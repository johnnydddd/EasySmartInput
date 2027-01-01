import { useRef, useState } from 'react';
import { HelpCircle, Pencil, Plus, Search, Trash2, Zap } from 'lucide-react';
import {
  PrimaryButton,
  SecondaryButton,
  SectionHeader,
  SettingsCard,
  SettingsGroup,
  ToggleSwitch,
} from '../components/Controls';
import type { DomainPack, InputPreferences, TextSnippet, UserPhrase } from '../types';

function isDomainEnabled(prefs: InputPreferences, id: number): boolean {
  if (id === 0) return prefs.software_terms;
  if (id === 1) return prefs.finance_terms;
  if (id === 2) return prefs.medical_terms;
  if (id === 3) return prefs.legal_terms;
  if (id >= 4 && id < 53) {
    // JS 位元運算超過 31 bit 需用 BigInt 精確操作
    return (BigInt(prefs.additional_domains) & (1n << BigInt(id - 4))) !== 0n;
  }
  return false;
}

function toggleDomainPatch(prefs: InputPreferences, id: number, enabled: boolean): Partial<InputPreferences> {
  if (id === 0) return { software_terms: enabled };
  if (id === 1) return { finance_terms: enabled };
  if (id === 2) return { medical_terms: enabled };
  if (id === 3) return { legal_terms: enabled };
  const bit = 1n << BigInt(id - 4);
  const current = BigInt(prefs.additional_domains);
  const next = enabled ? current | bit : current & ~bit;
  return { additional_domains: Number(next) };
}

export function DomainsPage({
  preferences,
  catalog,
  onPatch,
}: {
  preferences: InputPreferences;
  catalog: DomainPack[];
  onPatch: (patch: Partial<InputPreferences>) => void;
}) {
  const [query, setQuery] = useState('');
  const q = query.trim();
  const enabledCount = catalog.filter((pack) => isDomainEnabled(preferences, pack.id)).length;
  const visible = catalog.filter(
    (pack) => !q || pack.name.includes(q) || pack.examples.includes(q)
  );

  return (
    <div>
      <SectionHeader
        title="專業詞庫"
        right={
          <div className="flex items-center gap-2">
            <span className="rounded-full bg-[var(--accent-soft)] px-2.5 py-1 text-[12px] font-medium text-[var(--accent)]">
              已啟用 {enabledCount} / {catalog.length} 套
            </span>
            {enabledCount > 0 && (
              <SecondaryButton
                onClick={() =>
                  onPatch({
                    software_terms: false,
                    finance_terms: false,
                    medical_terms: false,
                    legal_terms: false,
                    additional_domains: 0,
                  })
                }
              >
                全部關閉
              </SecondaryButton>
            )}
          </div>
        }
      />

      <div className="relative mb-4">
        <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="搜尋領域名稱或範例詞…"
          className="h-9 w-full rounded-[6px] border border-[var(--border-strong)] bg-[var(--bg-input)] pr-3 pl-9 text-[13.5px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
        />
      </div>

      <SettingsGroup>
        {visible.length === 0 ? (
          <div className="rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)] py-8 text-center text-[13px] text-[var(--text-muted)]">
            找不到符合的詞庫
          </div>
        ) : (
          visible.map((pack) => {
            const checked = isDomainEnabled(preferences, pack.id);
            return (
              <SettingsCard
                key={pack.id}
                title={`${pack.name}  ·  ${pack.count.toLocaleString()} 詞`}
                subtitle={pack.examples}
                action={
                  <ToggleSwitch
                    checked={checked}
                    label={pack.name}
                    onChange={(next) => onPatch(toggleDomainPatch(preferences, pack.id, next))}
                  />
                }
              />
            );
          })
        )}
      </SettingsGroup>
    </div>
  );
}

export function SnippetsPage({
  preferences,
  snippets,
  onPatch,
  onSave,
  onRemove,
}: {
  preferences: InputPreferences;
  snippets: TextSnippet[];
  onPatch: (patch: Partial<InputPreferences>) => void;
  onSave: (trigger: string, expansion: string) => Promise<boolean>;
  onRemove: (trigger: string) => void;
}) {
  const [query, setQuery] = useState('');
  const [trigger, setTrigger] = useState('');
  const [expansion, setExpansion] = useState('');
  const [editingTrigger, setEditingTrigger] = useState<string | null>(null);

  const q = query.trim().toLowerCase();
  const visible = snippets.filter(
    (s) => !q || s.trigger.toLowerCase().includes(q) || s.expansion.toLowerCase().includes(q)
  );

  const submit = async () => {
    const ok = await onSave(editingTrigger ?? trigger.trim(), expansion);
    if (ok) {
      setEditingTrigger(null);
      setTrigger('');
      setExpansion('');
    }
  };

  return (
    <div>
      <SectionHeader title="快捷片語" />

      <SettingsGroup>
        <SettingsCard
          icon={<Zap className="h-4 w-4" />}
          title="啟用快捷片語提示"
          action={
            <ToggleSwitch
              checked={preferences.snippets_enabled}
              label="啟用快捷片語提示"
              onChange={(snippets_enabled) => onPatch({ snippets_enabled })}
            />
          }
        />
      </SettingsGroup>

      <SettingsGroup title={`已建立片語 (${snippets.length})`}>
        {snippets.length > 0 && (
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜尋代號或內容…"
            className="mb-2 h-8 w-full rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-3 text-[13px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
          />
        )}
        <div className="max-h-[190px] overflow-y-auto rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)]">
          {visible.length === 0 ? (
            <div className="px-4 py-6 text-center text-[13px] text-[var(--text-muted)]">
              尚未加入快捷片語
            </div>
          ) : (
            visible.map((item) => (
              <div
                key={item.trigger}
                className="flex items-center justify-between gap-3 border-b border-[var(--border-card)] px-4 py-2.5 last:border-b-0"
              >
                <div className="flex min-w-0 items-center gap-3">
                  <span className="shrink-0 rounded bg-[var(--bg-subtle)] px-2 py-0.5 font-mono text-[12.5px] font-medium text-[var(--text-primary)]">
                    {item.trigger}
                  </span>
                  <span className="truncate text-[13px] text-[var(--text-secondary)]">
                    {item.expansion.replace(/\r?\n/g, ' ↵ ')}
                  </span>
                </div>
                <div className="flex shrink-0 items-center gap-1.5">
                  <SecondaryButton
                    onClick={() => {
                      setEditingTrigger(item.trigger);
                      setTrigger(item.trigger);
                      setExpansion(item.expansion);
                    }}
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </SecondaryButton>
                  <SecondaryButton danger onClick={() => onRemove(item.trigger)}>
                    <Trash2 className="h-3.5 w-3.5" />
                  </SecondaryButton>
                </div>
              </div>
            ))
          )}
        </div>
      </SettingsGroup>

      <SettingsGroup title={editingTrigger ? `編輯片語 · ${editingTrigger}` : '新增片語'}>
        <div className="flex flex-col gap-2.5 rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)] p-4">
          <input
            type="text"
            value={trigger}
            disabled={editingTrigger !== null}
            onChange={(e) => setTrigger(e.target.value)}
            placeholder="代號（英文字母開頭，如 apiurl）"
            className="h-8.5 w-full rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-3 font-mono text-[13px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)] disabled:opacity-55"
          />
          <textarea
            value={expansion}
            onChange={(e) => setExpansion(e.target.value)}
            rows={4}
            placeholder="插入內容（支援多行）"
            className="w-full resize-y rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] p-2.5 font-mono text-[13px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
          />
          <div className="flex items-center gap-2">
            <PrimaryButton disabled={!trigger.trim() || !expansion} onClick={submit}>
              <Plus className="h-3.5 w-3.5" />
              {editingTrigger ? '儲存內容' : '新增片語'}
            </PrimaryButton>
            {editingTrigger && (
              <SecondaryButton
                onClick={() => {
                  setEditingTrigger(null);
                  setTrigger('');
                  setExpansion('');
                }}
              >
                取消編輯
              </SecondaryButton>
            )}
          </div>
        </div>
      </SettingsGroup>
    </div>
  );
}

export function ChineseDictionaryPage({
  phrases,
  onSuggestReading,
  onValidate,
  onSave,
  onRemove,
}: {
  phrases: UserPhrase[];
  onSuggestReading: (text: string) => Promise<string | null>;
  onValidate: (reading: string, text: string) => Promise<string | null>;
  onSave: (reading: string, text: string, previous?: UserPhrase | null) => Promise<boolean>;
  onRemove: (phrase: UserPhrase) => void;
}) {
  const [query, setQuery] = useState('');
  const [text, setText] = useState('');
  const [reading, setReading] = useState('');
  const [validation, setValidation] = useState<string | null>(null);
  const [editing, setEditing] = useState<UserPhrase | null>(null);
  // 追蹤最近一次自動帶入的注音與請求序號，避免覆蓋手動修改或過期回應
  const autoFilledReadingRef = useRef<string | null>(null);
  const suggestSeqRef = useRef(0);

  const q = query.trim();
  const visible = phrases.filter((p) => !q || p.text.includes(q) || p.reading.includes(q));

  const runValidation = async (nextReading: string, nextText: string) => {
    if (!nextReading.trim() || !nextText.trim()) {
      setValidation(null);
      return;
    }
    const err = await onValidate(nextReading, nextText);
    setValidation(err);
  };

  const handleTextChange = async (nextText: string) => {
    setText(nextText);
    const seq = ++suggestSeqRef.current;
    const canAutoFill = reading === '' || reading === autoFilledReadingRef.current;
    if (canAutoFill) {
      if (nextText === '') {
        autoFilledReadingRef.current = null;
        setReading('');
        setValidation(null);
        return;
      }
      const suggested = await onSuggestReading(nextText);
      if (seq !== suggestSeqRef.current) return;
      if (suggested) {
        autoFilledReadingRef.current = suggested;
        setReading(suggested);
        await runValidation(suggested, nextText);
        return;
      }
    }
    await runValidation(reading, nextText);
  };

  const submit = async () => {
    const ok = await onSave(reading, text, editing);
    if (ok) {
      suggestSeqRef.current += 1;
      autoFilledReadingRef.current = null;
      setEditing(null);
      setText('');
      setReading('');
      setValidation(null);
    }
  };

  return (
    <div>
      <SectionHeader title="中文詞庫" />

      <div className="relative mb-3">
        <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-[var(--text-muted)]" />
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="搜尋詞彙或注音讀音…"
          className="h-9 w-full rounded-[6px] border border-[var(--border-strong)] bg-[var(--bg-input)] pr-3 pl-9 text-[13.5px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
        />
      </div>

      <SettingsGroup title={`個人中文詞彙 (${phrases.length})`}>
        <div className="max-h-[210px] overflow-y-auto rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)]">
          {visible.length === 0 ? (
            <div className="px-4 py-6 text-center text-[13px] text-[var(--text-muted)]">
              {phrases.length === 0 ? '尚無個人中文詞彙' : '找不到符合的詞彙'}
            </div>
          ) : (
            visible.map((phrase) => (
              <div
                key={`${phrase.text}\0${phrase.reading}`}
                className="flex items-center justify-between border-b border-[var(--border-card)] px-4 py-2.5 last:border-b-0"
              >
                <div className="flex items-center gap-3">
                  <span className="text-[14px] font-medium text-[var(--text-primary)]">
                    {phrase.text}
                  </span>
                  <span className="text-[13px] text-[var(--text-secondary)]">{phrase.reading}</span>
                </div>
                <div className="flex items-center gap-1.5">
                  <SecondaryButton
                    onClick={() => {
                      suggestSeqRef.current += 1;
                      autoFilledReadingRef.current = null;
                      setEditing(phrase);
                      setText(phrase.text);
                      setReading(phrase.reading);
                      setValidation(null);
                    }}
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </SecondaryButton>
                  <SecondaryButton danger onClick={() => onRemove(phrase)}>
                    <Trash2 className="h-3.5 w-3.5" />
                  </SecondaryButton>
                </div>
              </div>
            ))
          )}
        </div>
      </SettingsGroup>

      <SettingsGroup
        title={editing ? `編輯詞彙 · ${editing.text}` : '新增詞彙'}
        titleExtra={
          <span className="group relative inline-flex items-center">
            <button
              type="button"
              aria-label="注音輸入格式說明：每個字的注音之間需以空白隔開，第一聲省略調號，例如 ㄌㄩˋ ㄐㄧㄝˋ"
              className="inline-flex h-4.5 w-4.5 cursor-help items-center justify-center rounded-full text-[var(--text-muted)] transition-colors hover:text-[var(--text-primary)] focus:text-[var(--text-primary)] focus:outline-none"
            >
              <HelpCircle className="h-3.5 w-3.5" />
            </button>
            <span
              role="tooltip"
              className="pointer-events-none invisible absolute top-1/2 left-full z-20 ml-2 w-max max-w-[360px] -translate-y-1/2 rounded-[6px] border border-[var(--border-strong)] bg-[var(--bg-card)] px-2.5 py-1.5 text-[12px] font-normal leading-relaxed text-[var(--text-primary)] opacity-0 shadow-md transition-opacity group-hover:visible group-hover:opacity-100 group-focus-within:visible group-focus-within:opacity-100"
            >
              每個字的注音之間需以空白隔開（第一聲省略調號），例如：ㄌㄩˋ ㄐㄧㄝˋ
            </span>
          </span>
        }
      >
        <div className="flex flex-col gap-2.5 rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)] p-4">
          <div className="grid grid-cols-2 gap-2.5">
            <input
              type="text"
              value={text}
              onChange={(e) => {
                void handleTextChange(e.target.value);
              }}
              placeholder="詞彙，例如 酷音"
              className="h-8.5 rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-3 text-[13px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
            />
            <input
              type="text"
              value={reading}
              onChange={(e) => {
                const next = e.target.value;
                if (next !== autoFilledReadingRef.current) {
                  autoFilledReadingRef.current = null;
                }
                setReading(next);
                void runValidation(next, text);
              }}
              placeholder="注音讀音，例如 ㄎㄨˋ ㄧㄣ"
              className="h-8.5 rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-3 text-[13px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
            />
          </div>
          {validation && <div className="text-[12px] text-[var(--danger)]">{validation}</div>}
          <div className="flex items-center gap-2">
            <PrimaryButton disabled={!text.trim() || !reading.trim() || validation !== null} onClick={submit}>
              <Plus className="h-3.5 w-3.5" />
              {editing ? '儲存變更' : '新增詞彙'}
            </PrimaryButton>
            {editing && (
              <SecondaryButton
                onClick={() => {
                  suggestSeqRef.current += 1;
                  autoFilledReadingRef.current = null;
                  setEditing(null);
                  setText('');
                  setReading('');
                  setValidation(null);
                }}
              >
                取消編輯
              </SecondaryButton>
            )}
          </div>
        </div>
      </SettingsGroup>
    </div>
  );
}

export function EnglishDictionaryPage({
  terms,
  onAdd,
  onRemove,
}: {
  terms: string[];
  onAdd: (term: string) => Promise<boolean>;
  onRemove: (term: string) => void;
}) {
  const [input, setInput] = useState('');
  const [query, setQuery] = useState('');
  const q = query.trim().toLowerCase();
  const visible = terms.filter((t) => !q || t.toLowerCase().includes(q));

  const submit = async () => {
    const trimmed = input.trim();
    if (!trimmed) return;
    if (await onAdd(trimmed)) setInput('');
  };

  return (
    <div>
      <SectionHeader title="英文詞庫" />

      <div className="mb-4 flex gap-2">
        <input
          type="text"
          value={input}
          onChange={(e) => setInput(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') void submit();
          }}
          placeholder="例如 MyBackend 或 Node.js"
          className="h-9 flex-1 rounded-[6px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-3 font-mono text-[13.5px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
        />
        <PrimaryButton disabled={!input.trim()} onClick={submit}>
          <Plus className="h-3.5 w-3.5" />
          新增
        </PrimaryButton>
      </div>

      <SettingsGroup title={`個人英文辨識詞 (${terms.length})`}>
        {terms.length > 6 && (
          <input
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="篩選詞彙…"
            className="mb-2 h-8 w-full rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-3 text-[13px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
          />
        )}
        <div className="max-h-[320px] overflow-y-auto rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)]">
          {visible.length === 0 ? (
            <div className="px-4 py-8 text-center text-[13px] text-[var(--text-muted)]">
              尚未加入英文辨識詞彙
            </div>
          ) : (
            visible.map((term) => (
              <div
                key={term}
                className="flex items-center justify-between border-b border-[var(--border-card)] px-4 py-2.5 last:border-b-0"
              >
                <span className="font-mono text-[13.5px] text-[var(--text-primary)]">{term}</span>
                <SecondaryButton danger onClick={() => onRemove(term)}>
                  <Trash2 className="h-3.5 w-3.5" />
                </SecondaryButton>
              </div>
            ))
          )}
        </div>
      </SettingsGroup>
    </div>
  );
}
