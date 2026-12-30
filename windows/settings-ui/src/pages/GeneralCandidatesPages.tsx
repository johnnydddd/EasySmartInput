import { useState } from 'react';
import {
  AppWindow,
  Bell,
  Clock,
  Keyboard,
  LayoutGrid,
  ListOrdered,
  Smile,
  Star,
  Type,
  X,
} from 'lucide-react';
import {
  KeyCap,
  SecondaryButton,
  SectionHeader,
  SegmentedControl,
  SettingsCard,
  SettingsGroup,
  Stepper,
  ToggleSwitch,
} from '../components/Controls';
import type {
  InputPreferences,
  PinnedCandidate,
  WindowsModeToggleKey,
  WindowsShortcutBinding,
  WindowsShortcutPreferences,
} from '../types';

type ShortcutActionKey = keyof WindowsShortcutPreferences;

const SHORTCUT_ACTIONS: { key: ShortcutActionKey; label: string }[] = [
  { key: 'toggle_input_mode', label: '切換中英模式' },
  { key: 'toggle_punctuation_width', label: '切換標點全半形' },
  { key: 'open_settings', label: '開啟設定' },
  { key: 'toggle_snippets', label: '開關快捷片語提示' },
];

const BOPOMOFO_MAP: Record<string, string> = {
  '1': 'ㄅ', q: 'ㄆ', a: 'ㄇ', z: 'ㄈ', '2': 'ㄉ', w: 'ㄊ', s: 'ㄋ', x: 'ㄌ',
  e: 'ㄍ', d: 'ㄎ', c: 'ㄏ', r: 'ㄐ', f: 'ㄑ', v: 'ㄒ', '5': 'ㄓ', t: 'ㄔ',
  g: 'ㄕ', b: 'ㄖ', y: 'ㄗ', h: 'ㄘ', n: 'ㄙ', u: 'ㄧ', j: 'ㄨ', m: 'ㄩ',
  '8': 'ㄚ', i: 'ㄛ', k: 'ㄜ', ',': 'ㄝ', '9': 'ㄞ', o: 'ㄟ', l: 'ㄠ', '.': 'ㄡ',
  '0': 'ㄢ', p: 'ㄣ', ';': 'ㄤ', '/': 'ㄥ', '-': 'ㄦ', '6': 'ˊ', '3': 'ˇ', '4': 'ˋ', '7': '˙',
};

function formatReading(raw: string): string {
  return [...raw.toLowerCase()].map((ch) => BOPOMOFO_MAP[ch] ?? ch).join('');
}

function vkLabel(vk: number): string {
  if (vk >= 0x30 && vk <= 0x39) return String.fromCharCode(vk);
  if (vk >= 0x41 && vk <= 0x5a) return String.fromCharCode(vk);
  if (vk >= 0x70 && vk <= 0x7b) return `F${vk - 0x6f}`;
  const oem: Record<number, string> = {
    0xba: ';', 0xbb: '=', 0xbc: ',', 0xbd: '-', 0xbe: '.', 0xbf: '/',
    0xc0: '`', 0xdb: '[', 0xdc: '\\', 0xdd: ']', 0xde: "'",
  };
  return oem[vk] ?? `0x${vk.toString(16).toUpperCase()}`;
}

function codeToWinVk(code: string): number | null {
  if (/^Key[A-Z]$/.test(code)) return code.charCodeAt(3);
  if (/^Digit[0-9]$/.test(code)) return code.charCodeAt(5);
  if (/^F([1-9]|1[0-2])$/.test(code)) return 0x6f + Number(code.slice(1));
  const table: Record<string, number> = {
    Semicolon: 0xba, Equal: 0xbb, Comma: 0xbc, Minus: 0xbd, Period: 0xbe,
    Slash: 0xbf, Backquote: 0xc0, BracketLeft: 0xdb, Backslash: 0xdc,
    BracketRight: 0xdd, Quote: 0xde,
  };
  return table[code] ?? null;
}

function formatBinding(binding: WindowsShortcutBinding | null): string[] {
  if (!binding) return [];
  const parts: string[] = [];
  if (binding.ctrl) parts.push('Ctrl');
  if (binding.alt) parts.push('Alt');
  if (binding.shift) parts.push('Shift');
  parts.push(vkLabel(binding.vk));
  return parts;
}

export function GeneralPage({
  preferences,
  onPatch,
  onError,
}: {
  preferences: InputPreferences;
  onPatch: (patch: Partial<InputPreferences>) => void;
  onError: (message: string) => void;
}) {
  const [recording, setRecording] = useState<ShortcutActionKey | null>(null);

  const handleShortcutKeyDown = (action: ShortcutActionKey, e: React.KeyboardEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      setRecording(null);
      return;
    }
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return;
    const vk = codeToWinVk(e.code);
    if (!vk || !e.ctrlKey || (!e.altKey && !e.shiftKey)) {
      onError('快捷鍵需使用 Ctrl + Alt 或 Ctrl + Shift，搭配英數、符號或功能鍵');
      return;
    }
    const nextBinding: WindowsShortcutBinding = {
      vk,
      ctrl: e.ctrlKey,
      alt: e.altKey,
      shift: e.shiftKey,
    };
    onPatch({
      windows_shortcuts: {
        ...preferences.windows_shortcuts,
        [action]: nextBinding,
      },
    });
    setRecording(null);
  };

  return (
    <div>
      <SectionHeader title="一般與快捷鍵" />

      <SettingsGroup title="中英模式與提示">
        <SettingsCard
          icon={<Keyboard className="h-4 w-4" />}
          title="中英切換鍵"
          action={
            <SegmentedControl<WindowsModeToggleKey>
              value={preferences.windows_mode_toggle_key}
              options={[
                { value: 'shift_tap', label: '單按 Shift' },
                { value: 'caps_lock', label: 'Caps Lock' },
                { value: 'both', label: '兩者皆可' },
                { value: 'disabled', label: '停用' },
              ]}
              onChange={(windows_mode_toggle_key) => onPatch({ windows_mode_toggle_key })}
            />
          }
        />

        <SettingsCard
          icon={<AppWindow className="h-4 w-4" />}
          title="依應用程式記憶中英文模式"
          action={
            <ToggleSwitch
              checked={preferences.remember_mode_per_app}
              label="依應用程式記憶中英文模式"
              onChange={(remember_mode_per_app) => onPatch({ remember_mode_per_app })}
            />
          }
        />

        <SettingsCard
          icon={<Bell className="h-4 w-4" />}
          title="切換時顯示模式浮動提示"
          action={
            <ToggleSwitch
              checked={preferences.show_mode_hint}
              label="切換時顯示模式浮動提示"
              onChange={(show_mode_hint) => onPatch({ show_mode_hint })}
            />
          }
        />

        <SettingsCard
          icon={<Clock className="h-4 w-4" />}
          title="提示顯示時間"
          action={
            <Stepper
              value={preferences.mode_hint_duration_ms}
              min={500}
              max={3000}
              step={100}
              disabled={!preferences.show_mode_hint}
              format={(ms) => `${(ms / 1000).toFixed(1)} 秒`}
              onChange={(mode_hint_duration_ms) => onPatch({ mode_hint_duration_ms })}
            />
          }
        />
      </SettingsGroup>

      <SettingsGroup title="自訂快捷鍵">
        {SHORTCUT_ACTIONS.map(({ key, label }) => {
          const binding = preferences.windows_shortcuts[key];
          const isRecording = recording === key;
          const keys = formatBinding(binding);
          return (
            <SettingsCard
              key={key}
              title={label}
              action={
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => setRecording(isRecording ? null : key)}
                    onKeyDown={isRecording ? (e) => handleShortcutKeyDown(key, e) : undefined}
                    onBlur={() => {
                      if (isRecording) setRecording(null);
                    }}
                    className={[
                      'flex h-8 min-w-[172px] cursor-pointer items-center justify-center gap-1 rounded-[5px] border px-2.5 text-[12.5px] transition-colors',
                      isRecording
                        ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                        : 'border-[var(--border-strong)] bg-[var(--bg-input)] text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)]',
                    ].join(' ')}
                  >
                    {isRecording ? (
                      '請按下組合鍵（Esc 取消）'
                    ) : keys.length > 0 ? (
                      keys.map((k) => <KeyCap key={k}>{k}</KeyCap>)
                    ) : (
                      '未設定'
                    )}
                  </button>
                  <SecondaryButton
                    disabled={!binding}
                    onClick={() =>
                      onPatch({
                        windows_shortcuts: {
                          ...preferences.windows_shortcuts,
                          [key]: null,
                        },
                      })
                    }
                  >
                    <X className="h-3.5 w-3.5" />
                  </SecondaryButton>
                </div>
              }
            />
          );
        })}
      </SettingsGroup>
    </div>
  );
}

export function CandidatesPage({
  preferences,
  pinnedCandidates,
  onPatch,
  onUnpin,
}: {
  preferences: InputPreferences;
  pinnedCandidates: PinnedCandidate[];
  onPatch: (patch: Partial<InputPreferences>) => void;
  onUnpin: (pin: PinnedCandidate) => void;
}) {
  const [pinQuery, setPinQuery] = useState('');
  const previewWords = ['測試', '候選', '文字'];
  const isHorizontal = preferences.candidate_orientation === 'horizontal';
  const filteredPins = pinnedCandidates.filter((pin) => {
    const q = pinQuery.trim();
    if (!q) return true;
    return pin.text.includes(q) || pin.reading.includes(q) || formatReading(pin.reading).includes(q);
  });

  return (
    <div>
      <SectionHeader title="候選字" />

      {/* 高擬真即時外觀預覽（即時反映字體大小、排列方式與深淺色主題） */}
      <SettingsGroup title="即時外觀預覽">
        <div className="flex min-h-[126px] items-center justify-center rounded-[8px] border border-[var(--border-card)] bg-[var(--bg-subtle)] p-5">
          <div
            className="rounded-[8px] border border-[var(--border-strong)] bg-[var(--bg-card-hover)] p-1.5 shadow-[0_8px_24px_rgba(0,0,0,0.12)]"
            style={{ fontSize: `${preferences.candidate_font_size}px` }}
          >
            <div className={isHorizontal ? 'flex items-center gap-1' : 'flex min-w-[164px] flex-col gap-0.5'}>
              {previewWords.map((word, idx) => {
                const selected = idx === 0;
                return (
                  <div
                    key={word}
                    className={[
                      'relative flex items-center justify-between gap-3 rounded-[6px] px-2.5 py-1',
                      selected ? 'bg-[var(--accent-soft)]' : '',
                    ].join(' ')}
                  >
                    {selected && (
                      <span className="absolute top-1.5 bottom-1.5 left-[2px] w-[3px] rounded-full bg-[var(--accent)]" />
                    )}
                    <div className="flex items-center gap-2">
                      <span
                        className={[
                          'inline-flex h-[18px] w-[18px] items-center justify-center rounded-[4px] text-[11px] font-semibold',
                          selected
                            ? 'bg-[var(--accent)] text-white dark:text-[#111]'
                            : 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]',
                        ].join(' ')}
                      >
                        {idx + 1}
                      </span>
                      <span className="leading-snug text-[var(--text-primary)]">{word}</span>
                    </div>
                    <Star
                      className={[
                        'h-3.5 w-3.5 shrink-0',
                        selected ? 'fill-amber-500 text-amber-500' : 'text-[var(--text-muted)] opacity-50',
                      ].join(' ')}
                    />
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      </SettingsGroup>

      <SettingsGroup title="外觀與分頁">
        <SettingsCard
          icon={<Smile className="h-4 w-4" />}
          title="Emoji 快選"
          action={
            <ToggleSwitch
              checked={preferences.emoji_enabled}
              label="Emoji 快選"
              onChange={(emoji_enabled) => onPatch({ emoji_enabled })}
            />
          }
        />

        <SettingsCard
          icon={<LayoutGrid className="h-4 w-4" />}
          title="排列方式"
          action={
            <SegmentedControl
              value={preferences.candidate_orientation}
              options={[
                { value: 'vertical', label: '垂直' },
                { value: 'horizontal', label: '水平' },
              ]}
              onChange={(candidate_orientation) => onPatch({ candidate_orientation })}
            />
          }
        />

        <SettingsCard
          icon={<Type className="h-4 w-4" />}
          title="字體大小"
          action={
            <Stepper
              value={preferences.candidate_font_size}
              min={12}
              max={32}
              format={(pt) => `${pt} pt`}
              onChange={(candidate_font_size) => onPatch({ candidate_font_size })}
            />
          }
        />

        <SettingsCard
          icon={<ListOrdered className="h-4 w-4" />}
          title="每頁候選數"
          action={
            <Stepper
              value={preferences.candidate_page_size}
              min={3}
              max={12}
              format={(n) => `${n} 個`}
              onChange={(candidate_page_size) => onPatch({ candidate_page_size })}
            />
          }
        />
      </SettingsGroup>

      <SettingsGroup title={`已置頂的詞 (${pinnedCandidates.length})`}>
        {pinnedCandidates.length > 0 && (
          <input
            type="text"
            value={pinQuery}
            onChange={(e) => setPinQuery(e.target.value)}
            placeholder="搜尋置頂詞或注音…"
            className="mb-2 h-8 w-full rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-3 text-[13px] text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
          />
        )}
        <div className="max-h-[220px] overflow-y-auto rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)]">
          {filteredPins.length === 0 ? (
            <div className="px-4 py-6 text-center text-[13px] text-[var(--text-muted)]">
              {pinnedCandidates.length === 0 ? '尚未置頂候選詞' : '找不到符合的置頂詞'}
            </div>
          ) : (
            filteredPins.map((pin) => (
              <div
                key={`${pin.reading}\0${pin.text}`}
                className="flex items-center justify-between border-b border-[var(--border-card)] px-4 py-2.5 last:border-b-0"
              >
                <div className="flex items-center gap-2.5">
                  <Star className="h-3.5 w-3.5 fill-amber-500 text-amber-500" />
                  <span className="text-[14px] font-medium text-[var(--text-primary)]">{pin.text}</span>
                  <span className="text-[12.5px] text-[var(--text-secondary)]">
                    {formatReading(pin.reading)}
                  </span>
                </div>
                <SecondaryButton onClick={() => onUnpin(pin)}>取消置頂</SecondaryButton>
              </div>
            ))
          )}
        </div>
      </SettingsGroup>
    </div>
  );
}
