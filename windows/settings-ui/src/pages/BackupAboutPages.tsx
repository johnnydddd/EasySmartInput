import { useState } from 'react';
import {
  AlertTriangle,
  Check,
  Copy,
  Download,
  ExternalLink,
  RefreshCw,
  Upload,
} from 'lucide-react';
import {
  BrandLogo,
  PrimaryButton,
  SecondaryButton,
  SectionHeader,
  SettingsCard,
  SettingsGroup,
} from '../components/Controls';
import type { BackupPreview, SettingsState, UpdateCheckResult } from '../types';

export function BackupPage({
  state,
  onExport,
  onPickPreview,
  onConfirmImport,
}: {
  state: SettingsState;
  onExport: () => void;
  onPickPreview: () => Promise<BackupPreview | null>;
  onConfirmImport: (path: string) => Promise<void>;
}) {
  const [preview, setPreview] = useState<BackupPreview | null>(null);

  const stats = [
    { label: '中文詞庫', count: state.user_phrases.length },
    { label: '英文詞庫', count: state.english_terms.length },
    { label: '快捷片語', count: state.snippets.length },
    { label: '置頂候選', count: state.pinned_candidates.length },
  ];

  return (
    <div>
      <SectionHeader title="備份與還原" />

      <SettingsGroup title="目前本機資料">
        <div className="grid grid-cols-4 gap-2.5">
          {stats.map((item) => (
            <div
              key={item.label}
              className="rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)] px-4 py-3.5"
            >
              <div className="text-[22px] font-semibold tabular-nums text-[var(--text-primary)]">
                {item.count}
              </div>
              <div className="mt-0.5 text-[12px] text-[var(--text-secondary)]">{item.label}</div>
            </div>
          ))}
        </div>
      </SettingsGroup>

      <SettingsGroup>
        <SettingsCard
          title="JSON 跨平台備份（與 macOS 互通）"
          action={
            <div className="flex items-center gap-2">
              <PrimaryButton onClick={onExport}>
                <Download className="h-3.5 w-3.5" />
                匯出備份…
              </PrimaryButton>
              <SecondaryButton
                onClick={async () => {
                  const picked = await onPickPreview();
                  if (picked) setPreview(picked);
                }}
              >
                <Upload className="h-3.5 w-3.5" />
                匯入並還原…
              </SecondaryButton>
            </div>
          }
        />
      </SettingsGroup>

      {/* 內嵌還原摘要確認對話框（取代阻斷式 Win32 MessageBoxW） */}
      {preview && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-6 backdrop-blur-[2px]">
          <div className="w-full max-w-[440px] rounded-[10px] border border-[var(--border-strong)] bg-[var(--bg-canvas)] p-5 shadow-2xl">
            <div className="flex items-center gap-2.5 text-[16px] font-semibold text-[var(--text-primary)]">
              <AlertTriangle className="h-5 w-5 text-amber-500" />
              還原這份備份？
            </div>
            <div className="mt-3 grid grid-cols-2 gap-2 rounded-[6px] border border-[var(--border-card)] bg-[var(--bg-card)] p-3 text-[13px]">
              <span>中文詞彙：{preview.user_phrases} 個</span>
              <span>英文詞彙：{preview.english_terms} 個</span>
              <span>快捷片語：{preview.snippets} 個</span>
              <span>置頂候選：{preview.pinned_candidates} 個</span>
            </div>
            <div className="mt-3 text-[12.5px] text-[var(--text-secondary)]">
              匯入會取代目前的偏好設定、個人詞庫、片語、置頂與選字頻率。
            </div>
            <div className="mt-5 flex justify-end gap-2">
              <SecondaryButton onClick={() => setPreview(null)}>取消</SecondaryButton>
              <PrimaryButton
                onClick={async () => {
                  const target = preview.path;
                  setPreview(null);
                  await onConfirmImport(target);
                }}
              >
                匯入並取代
              </PrimaryButton>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

export function AboutPage({
  version,
  build,
  updateResult,
  onCheckUpdate,
  onOpenUrl,
}: {
  version: string;
  build: number;
  updateResult: UpdateCheckResult;
  onCheckUpdate: () => void;
  onOpenUrl: (url: string) => void;
}) {
  const [copied, setCopied] = useState(false);

  const copyVersion = () => {
    void navigator.clipboard?.writeText(`EasySmartInput v${version} (build ${build})`);
    setCopied(true);
    setTimeout(() => setCopied(false), 1400);
  };

  return (
    <div>
      <SectionHeader title="關於" />

      <div className="mb-5 flex flex-col items-center rounded-[8px] border border-[var(--border-card)] bg-[var(--bg-card)] py-7">
        <BrandLogo size={72} />
        <div className="mt-3 text-[22px] font-semibold text-[var(--text-primary)]">
          EasySmartInput
        </div>
        <div className="mt-1 text-[13px] text-[var(--text-secondary)]">
          Windows 繁體中文注音與中英混打輸入法
        </div>
        <div className="mt-3 flex items-center gap-2">
          <SecondaryButton onClick={() => onOpenUrl('https://github.com/johnnydddd/EasySmartInput')}>
            <ExternalLink className="h-3.5 w-3.5" />
            GitHub 專案
          </SecondaryButton>
        </div>
      </div>

      <SettingsGroup title="版本與更新">
        <SettingsCard
          title={`v${version}`}
          subtitle={`組建編號 ${build}`}
          action={
            <div className="flex items-center gap-2">
              <SecondaryButton onClick={copyVersion}>
                {copied ? <Check className="h-3.5 w-3.5 text-[var(--success)]" /> : <Copy className="h-3.5 w-3.5" />}
                {copied ? '已複製' : '複製版本'}
              </SecondaryButton>
              <PrimaryButton disabled={updateResult.status === 'checking'} onClick={onCheckUpdate}>
                <RefreshCw
                  className={['h-3.5 w-3.5', updateResult.status === 'checking' ? 'animate-spin' : ''].join(' ')}
                />
                {updateResult.status === 'checking' ? '檢查中…' : '檢查更新'}
              </PrimaryButton>
            </div>
          }
        >
          <div className="flex items-center justify-between gap-3 text-[13px]">
            <span
              className={
                updateResult.status === 'error'
                  ? 'text-[var(--danger)]'
                  : 'text-[var(--text-secondary)]'
              }
            >
              {updateResult.message}
            </span>
            {updateResult.status === 'available' && updateResult.release_url && (
              <SecondaryButton onClick={() => onOpenUrl(updateResult.release_url!)}>
                <ExternalLink className="h-3.5 w-3.5" />
                下載 v{updateResult.latest_version}
              </SecondaryButton>
            )}
          </div>
        </SettingsCard>
      </SettingsGroup>
    </div>
  );
}
