import {
  Brain,
  Cpu,
  Download,
  Eye,
  FolderOpen,
  HardDrive,
  Pilcrow,
  Sparkles,
  Trash2,
  X,
} from 'lucide-react';
import {
  KeyCap,
  PrimaryButton,
  SecondaryButton,
  SectionHeader,
  SegmentedControl,
  SettingsCard,
  SettingsGroup,
  ToggleSwitch,
} from '../components/Controls';
import type {
  AiExecutionProvider,
  AiModelTier,
  AiStatusSnapshot,
  InputPreferences,
  PunctuationWidth,
} from '../types';

const TIER_META: Record<
  AiModelTier,
  { name: string; model: string; size: string; framework: string }
> = {
  standard: {
    name: '標準版 102M',
    model: 'MacBERT Base TW（台灣繁中雙任務 · 102M）',
    size: '約 196 MB',
    framework: 'ONNX Runtime INT8 雙任務（選字＋智慧標點）',
  },
  advanced: {
    name: '進階版 325M',
    model: 'MacBERT Large TW（台灣繁中雙任務 · 325M）',
    size: '約 429 MiB',
    framework: 'ONNX Runtime INT8 雙任務（選字＋智慧標點）',
  },
};

export function IntelligencePage({
  preferences,
  ai,
  onPatch,
  onDownload,
  onImportArchive,
  onCancelDownload,
  onRemoveModel,
}: {
  preferences: InputPreferences;
  ai: AiStatusSnapshot;
  onPatch: (patch: Partial<InputPreferences>) => void;
  onDownload: (tier: AiModelTier) => void;
  onImportArchive: (tier: AiModelTier) => void;
  onCancelDownload: (tier: AiModelTier) => void;
  onRemoveModel: (tier: AiModelTier) => void;
}) {
  const tier = preferences.ai_model_tier;
  const meta = TIER_META[tier];
  const tierStatus = tier === 'standard' ? ai.standard : ai.advanced;

  const statusBadge = (() => {
    switch (tierStatus.state) {
      case 'not_installed':
        return <span className="text-[12.5px] text-[var(--text-secondary)]">尚未下載</span>;
      case 'downloading':
        return (
          <span className="text-[12.5px] font-medium text-[var(--accent)]">
            下載中 {Math.round(tierStatus.progress * 100)}%
          </span>
        );
      case 'verifying':
        return <span className="text-[12.5px] font-medium text-[var(--accent)]">驗證與安裝中…</span>;
      case 'installed':
        return (
          <span className="inline-flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--success)]">
            <span className="h-2 w-2 rounded-full bg-[var(--success)]" />
            {preferences.ai_candidate_ranking_enabled
              ? `已就緒 · ${tierStatus.active_provider || 'ONNX'}`
              : '已安裝 · 已停用'}
          </span>
        );
      case 'failed':
        return <span className="text-[12.5px] font-medium text-[var(--danger)]">安裝失敗</span>;
    }
  })();

  return (
    <div>
      <SectionHeader title="智慧選字" />

      <SettingsGroup>
        <SettingsCard
          icon={<Brain className="h-4 w-4" />}
          title="啟用本機 AI 智慧選字與標點輔助"
          action={
            <ToggleSwitch
              checked={preferences.ai_candidate_ranking_enabled}
              disabled={!ai.has_runtime}
              label="啟用本機 AI 智慧選字與標點輔助"
              onChange={(ai_candidate_ranking_enabled) => onPatch({ ai_candidate_ranking_enabled })}
            />
          }
        />

        <SettingsCard
          icon={<Eye className="h-4 w-4" />}
          title="顯示 AI 提示膠囊"
          action={
            <ToggleSwitch
              checked={preferences.show_ai_hint}
              label="顯示 AI 提示膠囊"
              onChange={(show_ai_hint) => onPatch({ show_ai_hint })}
            />
          }
        />

        <SettingsCard
          icon={<Sparkles className="h-4 w-4" />}
          title="模型分級"
          action={
            <SegmentedControl<AiModelTier>
              value={tier}
              options={[
                { value: 'standard', label: '標準版 102M' },
                { value: 'advanced', label: '進階版 325M' },
              ]}
              onChange={(ai_model_tier) => onPatch({ ai_model_tier })}
            />
          }
        />

        <SettingsCard
          icon={<Cpu className="h-4 w-4" />}
          title="推論運算裝置"
          action={
            <SegmentedControl<AiExecutionProvider>
              value={preferences.ai_execution_provider}
              options={[
                { value: 'auto', label: '自動' },
                { value: 'directml', label: 'DirectML GPU' },
                { value: 'cpu', label: '僅 CPU' },
              ]}
              onChange={(ai_execution_provider) => onPatch({ ai_execution_provider })}
            />
          }
        />
      </SettingsGroup>

      <SettingsGroup title={`本機模型（${meta.name}）`}>
        <SettingsCard icon={<HardDrive className="h-4 w-4" />} title={meta.model} action={statusBadge}>
          <div className="grid grid-cols-[100px_1fr] gap-y-2 text-[13px]">
            <span className="text-[var(--text-secondary)]">推論框架</span>
            <span className="text-[var(--text-primary)]">{meta.framework}</span>
            <span className="text-[var(--text-secondary)]">下載大小</span>
            <span className="text-[var(--text-primary)]">{meta.size}</span>
          </div>

          {(tierStatus.state === 'downloading' || tierStatus.state === 'verifying') && (
            <div className="mt-3.5">
              <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-subtle)]">
                <div
                  className="h-full rounded-full bg-[var(--accent)] transition-all"
                  style={{
                    width: `${
                      tierStatus.state === 'verifying'
                        ? 100
                        : Math.max(4, Math.round(tierStatus.progress * 100))
                    }%`,
                  }}
                />
              </div>
            </div>
          )}

          {tierStatus.state === 'failed' && tierStatus.error && (
            <div className="mt-2.5 text-[12.5px] text-[var(--danger)]">{tierStatus.error}</div>
          )}

          <div className="mt-4 flex flex-wrap items-center gap-2">
            {(tierStatus.state === 'not_installed' || tierStatus.state === 'failed') && (
              <>
                <PrimaryButton onClick={() => onDownload(tier)}>
                  <Download className="h-3.5 w-3.5" />
                  {tierStatus.state === 'failed' ? '重新下載模型' : '下載模型'}
                </PrimaryButton>
                <SecondaryButton onClick={() => onImportArchive(tier)}>
                  <FolderOpen className="h-3.5 w-3.5" />
                  從本機 ZIP 匯入…
                </SecondaryButton>
              </>
            )}

            {(tierStatus.state === 'downloading' || tierStatus.state === 'verifying') && (
              <SecondaryButton onClick={() => onCancelDownload(tier)}>
                <X className="h-3.5 w-3.5" />
                取消
              </SecondaryButton>
            )}

            {tierStatus.state === 'installed' && (
              <SecondaryButton danger onClick={() => onRemoveModel(tier)}>
                <Trash2 className="h-3.5 w-3.5" />
                移除模型
              </SecondaryButton>
            )}
          </div>
        </SettingsCard>
      </SettingsGroup>
    </div>
  );
}

const PUNCTUATION_SHORTCUTS = [
  { keys: ['Ctrl', ','], output: '，', label: '全形逗號' },
  { keys: ['Ctrl', '.'], output: '。', label: '全形句號' },
  { keys: ['Ctrl', ';'], output: '；', label: '全形分號' },
  { keys: ['Ctrl', "'"], output: '、', label: '頓號' },
  { keys: ['Ctrl', '['], output: '「', label: '左引號' },
  { keys: ['Ctrl', ']'], output: '」', label: '右引號' },
  { keys: ['Shift', 'Enter'], output: '原文', label: '略過智慧標點直接送出' },
];

export function PunctuationPage({
  preferences,
  onPatch,
}: {
  preferences: InputPreferences;
  onPatch: (patch: Partial<InputPreferences>) => void;
}) {
  return (
    <div>
      <SectionHeader title="標點符號" />

      <SettingsGroup>
        <SettingsCard
          icon={<Pilcrow className="h-4 w-4" />}
          title="混打標點模式"
          action={
            <SegmentedControl<PunctuationWidth>
              value={preferences.punctuation_width}
              options={[
                { value: 'half', label: '半形 , . [ ]' },
                { value: 'full', label: '全形 ，。「」' },
                { value: 'smart', label: '智慧' },
              ]}
              onChange={(punctuation_width) => onPatch({ punctuation_width })}
            />
          }
        />
      </SettingsGroup>

      <SettingsGroup title="Windows 標點快捷鍵對照">
        <div className="overflow-hidden rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)]">
          {PUNCTUATION_SHORTCUTS.map((row) => (
            <div
              key={row.keys.join('+')}
              className="flex items-center justify-between border-b border-[var(--border-card)] px-4 py-2.5 last:border-b-0"
            >
              <div className="flex items-center gap-1.5">
                {row.keys.map((k, idx) => (
                  <span key={k} className="inline-flex items-center gap-1.5">
                    {idx > 0 && <span className="text-[12px] text-[var(--text-muted)]">+</span>}
                    <KeyCap>{k}</KeyCap>
                  </span>
                ))}
              </div>
              <div className="flex items-center gap-3">
                <span className="text-[12.5px] text-[var(--text-secondary)]">{row.label}</span>
                <span className="min-w-[34px] text-center font-mono text-[15px] font-semibold text-[var(--text-primary)]">
                  {row.output}
                </span>
              </div>
            </div>
          ))}
        </div>
      </SettingsGroup>
    </div>
  );
}
