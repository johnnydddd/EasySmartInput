import type { ReactNode } from 'react';
import { Minus, Plus } from 'lucide-react';

export function SectionHeader({
  title,
  right,
}: {
  title: string;
  right?: ReactNode;
}) {
  return (
    <div className="mb-5 flex items-center justify-between gap-4">
      <h1 className="text-[22px] font-semibold tracking-tight text-[var(--text-primary)]">{title}</h1>
      {right}
    </div>
  );
}

export function SettingsGroup({
  title,
  titleExtra,
  children,
}: {
  title?: string;
  titleExtra?: ReactNode;
  children: ReactNode;
}) {
  return (
    <section className="mb-5">
      {title && (
        <div className="mb-2 flex items-center gap-1.5 px-0.5">
          <h2 className="text-[13px] font-semibold text-[var(--text-secondary)]">{title}</h2>
          {titleExtra}
        </div>
      )}
      <div className="flex flex-col gap-[3px]">{children}</div>
    </section>
  );
}

export function SettingsCard({
  icon,
  title,
  subtitle,
  action,
  children,
}: {
  icon?: ReactNode;
  title: string;
  subtitle?: string;
  action?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <div className="rounded-[7px] border border-[var(--border-card)] bg-[var(--bg-card)] px-4 py-3.5 transition-colors hover:bg-[var(--bg-card-hover)]">
      <div className="flex items-center justify-between gap-4">
        <div className="flex min-w-0 items-center gap-3.5">
          {icon && <div className="shrink-0 text-[var(--text-secondary)]">{icon}</div>}
          <div className="min-w-0">
            <div className="truncate text-[14px] font-normal text-[var(--text-primary)]">{title}</div>
            {subtitle && (
              <div className="mt-0.5 text-[12px] text-[var(--text-secondary)]">{subtitle}</div>
            )}
          </div>
        </div>
        {action && <div className="shrink-0">{action}</div>}
      </div>
      {children && <div className="mt-3 border-t border-[var(--border-card)] pt-3">{children}</div>}
    </div>
  );
}

export function ToggleSwitch({
  checked,
  disabled,
  onChange,
  label,
}: {
  checked: boolean;
  disabled?: boolean;
  onChange: (next: boolean) => void;
  label?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={[
        'relative inline-flex h-[20px] w-[40px] shrink-0 items-center rounded-full border transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)]',
        checked
          ? 'border-[var(--accent)] bg-[var(--accent)]'
          : 'border-[var(--border-strong)] bg-transparent',
        disabled ? 'cursor-not-allowed opacity-45' : 'cursor-pointer',
      ].join(' ')}
    >
      <span
        className={[
          'inline-block h-[12px] w-[12px] rounded-full transition-transform',
          checked
            ? 'translate-x-[22px] bg-white dark:bg-[#1a1a1a]'
            : 'translate-x-[3px] bg-[var(--text-secondary)]',
        ].join(' ')}
      />
    </button>
  );
}

export function SegmentedControl<T extends string>({
  value,
  options,
  onChange,
}: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (next: T) => void;
}) {
  return (
    <div className="inline-flex rounded-[6px] border border-[var(--border-card)] bg-[var(--bg-subtle)] p-[3px]">
      {options.map((option) => {
        const active = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            onClick={() => onChange(option.value)}
            className={[
              'cursor-pointer rounded-[4px] px-3 py-1 text-[13px] transition-all',
              active
                ? 'bg-[var(--bg-card-hover)] font-medium text-[var(--text-primary)] shadow-[0_1px_2px_rgba(0,0,0,0.08)]'
                : 'text-[var(--text-secondary)] hover:text-[var(--text-primary)]',
            ].join(' ')}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}

export function Stepper({
  value,
  min,
  max,
  step = 1,
  format,
  disabled,
  onChange,
}: {
  value: number;
  min: number;
  max: number;
  step?: number;
  format?: (val: number) => string;
  disabled?: boolean;
  onChange: (next: number) => void;
}) {
  return (
    <div className="inline-flex items-center gap-1.5">
      <button
        type="button"
        disabled={disabled || value <= min}
        onClick={() => onChange(Math.max(min, value - step))}
        className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-[5px] border border-[var(--border-card)] bg-[var(--bg-input)] text-[var(--text-primary)] hover:bg-[var(--bg-subtle)] disabled:cursor-not-allowed disabled:opacity-40"
      >
        <Minus className="h-3.5 w-3.5" />
      </button>
      <span className="min-w-[54px] text-center text-[13px] font-medium tabular-nums text-[var(--text-primary)]">
        {format ? format(value) : value}
      </span>
      <button
        type="button"
        disabled={disabled || value >= max}
        onClick={() => onChange(Math.min(max, value + step))}
        className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-[5px] border border-[var(--border-card)] bg-[var(--bg-input)] text-[var(--text-primary)] hover:bg-[var(--bg-subtle)] disabled:cursor-not-allowed disabled:opacity-40"
      >
        <Plus className="h-3.5 w-3.5" />
      </button>
    </div>
  );
}

export function KeyCap({ children }: { children: ReactNode }) {
  return (
    <kbd className="inline-flex min-w-[26px] items-center justify-center rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-1.5 py-0.5 font-mono text-[12px] font-medium text-[var(--text-primary)] shadow-[0_1px_0_var(--border-card)]">
      {children}
    </kbd>
  );
}

export function PrimaryButton({
  children,
  disabled,
  onClick,
}: {
  children: ReactNode;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className="inline-flex cursor-pointer items-center gap-1.5 rounded-[5px] bg-[var(--accent)] px-3.5 py-1.5 text-[13px] font-medium text-white transition-opacity hover:opacity-90 disabled:cursor-not-allowed disabled:opacity-45 dark:text-[#111]"
    >
      {children}
    </button>
  );
}

export function SecondaryButton({
  children,
  danger,
  disabled,
  onClick,
}: {
  children: ReactNode;
  danger?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      disabled={disabled}
      onClick={onClick}
      className={[
        'inline-flex cursor-pointer items-center gap-1.5 rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-input)] px-3 py-1.5 text-[13px] transition-colors hover:bg-[var(--bg-subtle)] disabled:cursor-not-allowed disabled:opacity-45',
        danger ? 'text-[var(--danger)]' : 'text-[var(--text-primary)]',
      ].join(' ')}
    >
      {children}
    </button>
  );
}

/** 品牌溫潤瓷白圓角 Logo（與 Windows .ico 與 macOS App Icon 一致） */
export function BrandLogo({ size = 48 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 300 300" aria-hidden="true" className="shrink-0">
      <rect
        x="6"
        y="6"
        width="288"
        height="288"
        rx="62"
        fill="#F4EFE6"
        stroke="rgba(48,52,59,0.18)"
        strokeWidth="6"
      />
      <text
        x="102"
        y="152"
        textAnchor="middle"
        fontFamily="Microsoft JhengHei UI, PingFang TC, sans-serif"
        fontWeight="700"
        fontSize="118"
        fill="#B3392F"
      >
        中
      </text>
      <line
        x1="128"
        y1="202"
        x2="180"
        y2="108"
        stroke="#30343B"
        strokeOpacity="0.65"
        strokeWidth="12"
        strokeLinecap="round"
      />
      <text
        x="212"
        y="244"
        textAnchor="middle"
        fontFamily="Segoe UI Variable, Helvetica Neue, sans-serif"
        fontWeight="700"
        fontSize="114"
        fill="#30343B"
      >
        E
      </text>
    </svg>
  );
}
