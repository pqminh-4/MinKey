import {
  useEffect,
  useId,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type ReactNode,
} from "react";
import { Check, ChevronDown } from "lucide-react";

/* ============================================================================
   SurfaceCard
   ============================================================================ */

interface SurfaceCardProps {
  children: ReactNode;
  className?: string;
  padded?: boolean;
}

export function SurfaceCard({
  children,
  className = "",
  padded = true,
}: SurfaceCardProps) {
  return (
    <div
      className={`surface-card rounded-xl ${padded ? "p-4 sm:p-5" : ""} ${className}`}
    >
      {children}
    </div>
  );
}

/* ============================================================================
   PageHeader
   ============================================================================ */

interface PageHeaderProps {
  title: string;
  subtitle: string;
  rightSlot?: ReactNode;
}

export function PageHeader({ title, subtitle, rightSlot }: PageHeaderProps) {
  return (
    <div className="flex flex-wrap items-start justify-between gap-4 pb-1">
      <div className="min-w-0">
        <h1 className="text-[19px] font-semibold tracking-[-0.02em] text-[var(--text-primary)] leading-tight">
          {title}
        </h1>
        <p className="mt-1 text-[12.5px] text-[var(--text-secondary)] leading-relaxed">
          {subtitle}
        </p>
      </div>
      {rightSlot && <div className="shrink-0">{rightSlot}</div>}
    </div>
  );
}

/* ============================================================================
   SettingGroup & SettingRow & SwitchRow (Linear / Fluent grouped rows)
   ============================================================================ */

interface SettingGroupProps {
  title?: string;
  description?: string;
  rightSlot?: ReactNode;
  children: ReactNode;
  className?: string;
}

export function SettingGroup({
  title,
  description,
  rightSlot,
  children,
  className = "",
}: SettingGroupProps) {
  return (
    <section className={`space-y-2 ${className}`}>
      {(title || rightSlot) && (
        <div className="flex flex-wrap items-center justify-between gap-2 px-0.5">
          <div>
            {title && (
              <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
                {title}
              </h2>
            )}
            {description && (
              <p className="text-[11.5px] text-[var(--text-muted)]">
                {description}
              </p>
            )}
          </div>
          {rightSlot && <div className="shrink-0">{rightSlot}</div>}
        </div>
      )}
      <div className="setting-group">{children}</div>
    </section>
  );
}

interface SettingRowProps {
  label: string;
  description?: string;
  badge?: ReactNode;
  control: ReactNode;
  onClick?: () => void;
}

export function SettingRow({
  label,
  description,
  badge,
  control,
  onClick,
}: SettingRowProps) {
  return (
    <div
      onClick={onClick}
      className={`setting-row flex items-center justify-between gap-4 px-4 py-3 ${
        onClick ? "setting-row-interactive cursor-pointer" : ""
      }`}
    >
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[13px] font-medium text-[var(--text-primary)] leading-snug">
            {label}
          </span>
          {badge}
        </div>
        {description && (
          <p className="mt-0.5 text-[12px] text-[var(--text-secondary)] leading-relaxed">
            {description}
          </p>
        )}
      </div>
      <div className="shrink-0">{control}</div>
    </div>
  );
}

/* ============================================================================
   Switch & SwitchRow
   ============================================================================ */

interface SwitchProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  ariaLabel?: string;
  size?: "sm" | "md";
  disabled?: boolean;
}

export function Switch({
  checked,
  onChange,
  ariaLabel,
  size = "md",
  disabled = false,
}: SwitchProps) {
  const isSm = size === "sm";
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      disabled={disabled}
      onClick={(e) => {
        e.stopPropagation();
        if (!disabled) onChange(!checked);
      }}
      className={`relative inline-flex shrink-0 items-center rounded-full border transition-colors cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)] ${
        isSm ? "h-5 w-9" : "h-[22px] w-10"
      }`}
      style={{
        backgroundColor: checked ? "var(--accent)" : "var(--toggle-off-bg)",
        borderColor: checked ? "var(--accent)" : "var(--toggle-off-border)",
      }}
    >
      <span
        aria-hidden="true"
        className={`inline-block rounded-full bg-white transition-transform ${
          isSm ? "h-3.5 w-3.5" : "h-4 w-4"
        }`}
        style={{
          transform: checked
            ? isSm
              ? "translateX(17px)"
              : "translateX(19px)"
            : "translateX(2px)",
        }}
      />
    </button>
  );
}

interface SwitchRowProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  description?: string;
  badge?: ReactNode;
  disabled?: boolean;
}

export function SwitchRow({
  checked,
  onChange,
  label,
  description,
  badge,
  disabled = false,
}: SwitchRowProps) {
  return (
    <div
      role="switch"
      aria-checked={checked}
      aria-disabled={disabled}
      tabIndex={disabled ? -1 : 0}
      onClick={() => !disabled && onChange(!checked)}
      onKeyDown={(e) => {
        if (!disabled && (e.key === "Enter" || e.key === " ")) {
          e.preventDefault();
          onChange(!checked);
        }
      }}
      className={`setting-row setting-row-interactive flex items-center justify-between gap-4 px-4 py-3 cursor-pointer focus-visible:outline-2 focus-visible:outline-inset focus-visible:outline-[var(--accent)] ${
        disabled ? "opacity-55 cursor-not-allowed" : ""
      }`}
    >
      <div className="min-w-0 flex-1">
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[13px] font-medium text-[var(--text-primary)] leading-snug">
            {label}
          </span>
          {badge}
        </div>
        {description && (
          <p className="mt-0.5 text-[12px] text-[var(--text-secondary)] leading-relaxed">
            {description}
          </p>
        )}
      </div>

      <span
        aria-hidden="true"
        className="relative inline-flex h-[22px] w-10 shrink-0 items-center rounded-full border transition-colors"
        style={{
          backgroundColor: checked ? "var(--accent)" : "var(--toggle-off-bg)",
          borderColor: checked ? "var(--accent)" : "var(--toggle-off-border)",
        }}
      >
        <span
          className="inline-block h-4 w-4 rounded-full bg-white transition-transform"
          style={{
            transform: checked ? "translateX(19px)" : "translateX(2px)",
          }}
        />
      </span>
    </div>
  );
}

/* ============================================================================
   Button
   ============================================================================ */

type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
type ButtonSize = "sm" | "md";

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
  children: ReactNode;
}

export function Button({
  variant = "secondary",
  size = "md",
  className = "",
  children,
  style,
  ...rest
}: ButtonProps) {
  const sizeCls =
    size === "sm"
      ? "h-8 px-2.5 text-[12px] gap-1.5 rounded-lg"
      : "h-9 px-3.5 text-[12.5px] gap-1.5 rounded-lg";

  let variantCls = "";
  let variantStyle: React.CSSProperties = {};

  if (variant === "primary") {
    variantCls =
      "font-semibold border border-transparent hover:brightness-110 active:brightness-95";
    variantStyle = {
      backgroundColor: "var(--accent)",
      color: "var(--accent-fg)",
    };
  } else if (variant === "secondary") {
    variantCls =
      "font-medium border border-[var(--border-default)] bg-[var(--bg-elevated)] text-[var(--text-primary)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-surface-hover)]";
  } else if (variant === "danger") {
    variantCls = "font-semibold border hover:brightness-110";
    variantStyle = {
      backgroundColor: "var(--status-err-bg)",
      borderColor: "var(--status-err-border)",
      color: "var(--status-err)",
    };
  } else {
    variantCls =
      "font-medium border border-transparent text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]";
  }

  return (
    <button
      type="button"
      className={`inline-flex items-center justify-center shrink-0 transition-colors cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-[var(--accent)] ${sizeCls} ${variantCls} ${className}`}
      style={{ ...variantStyle, ...style }}
      {...rest}
    >
      {children}
    </button>
  );
}

/* ============================================================================
   SegmentedControl
   ============================================================================ */

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
}

interface SegmentedControlProps<T extends string> {
  options: Array<SegmentedOption<T>>;
  value: T;
  onChange: (next: T) => void;
  ariaLabel?: string;
  size?: "sm" | "md";
  fullWidth?: boolean;
}

export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  ariaLabel,
  size = "md",
  fullWidth = false,
}: SegmentedControlProps<T>) {
  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className={`inline-flex items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-recessed)] p-0.5 ${
        fullWidth ? "w-full" : ""
      }`}
    >
      {options.map((opt) => {
        const active = opt.value === value;
        return (
          <button
            key={opt.value}
            type="button"
            role="radio"
            aria-checked={active}
            onClick={() => onChange(opt.value)}
            className={`inline-flex items-center justify-center rounded-[7px] font-medium transition-colors cursor-pointer ${
              fullWidth ? "flex-1" : ""
            } ${size === "sm" ? "px-2.5 py-1 text-[11.5px]" : "px-3 py-1.5 text-[12px]"} ${
              active
                ? "bg-[var(--bg-surface)] text-[var(--text-primary)] border border-[var(--border-default)]"
                : "border border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            }`}
          >
            {opt.label}
          </button>
        );
      })}
    </div>
  );
}

/* ============================================================================
   SelectField (Accessible custom dropdown replacing raw HTML <select>)
   ============================================================================ */

export interface SelectOption<T extends string> {
  value: T;
  label: string;
  hint?: string;
}

interface SelectFieldProps<T extends string> {
  options: Array<SelectOption<T>>;
  value: T;
  onChange: (next: T) => void;
  ariaLabel?: string;
  size?: "sm" | "md";
  align?: "left" | "right";
  className?: string;
}

export function SelectField<T extends string>({
  options,
  value,
  onChange,
  ariaLabel,
  size = "md",
  align = "left",
  className = "",
}: SelectFieldProps<T>) {
  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(0);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const listboxId = useId();

  const currentIdx = Math.max(
    0,
    options.findIndex((o) => o.value === value)
  );
  const current = options[currentIdx] ?? options[0];

  useEffect(() => {
    if (!open) return;
    setActiveIndex(currentIdx);

    const onPointerDown = (e: MouseEvent) => {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        setOpen(false);
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIndex((prev) => (prev + 1) % options.length);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIndex((prev) => (prev - 1 + options.length) % options.length);
      } else if (e.key === "Enter") {
        e.preventDefault();
        const picked = options[activeIndex];
        if (picked) {
          onChange(picked.value);
          setOpen(false);
        }
      }
    };

    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [activeIndex, currentIdx, onChange, open, options]);

  return (
    <div ref={containerRef} className={`relative ${className}`}>
      <button
        type="button"
        role="combobox"
        aria-expanded={open}
        aria-controls={listboxId}
        aria-label={ariaLabel}
        onClick={() => setOpen((prev) => !prev)}
        className={`flex w-full items-center justify-between gap-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-recessed)] text-left text-[var(--text-primary)] hover:border-[var(--border-strong)] transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${
          size === "sm"
            ? "h-7.5 px-2.5 text-[12px]"
            : "h-9 px-3 text-[12.5px]"
        }`}
      >
        <span className="truncate font-medium">{current?.label ?? value}</span>
        <ChevronDown
          className={`h-3.5 w-3.5 shrink-0 text-[var(--text-muted)] transition-transform ${
            open ? "rotate-180" : ""
          }`}
        />
      </button>

      {open && (
        <div
          id={listboxId}
          role="listbox"
          className={`surface-overlay mk-fade-in absolute z-40 mt-1 min-w-full max-h-60 overflow-y-auto rounded-lg p-1 ${
            align === "right" ? "right-0" : "left-0"
          }`}
        >
          {options.map((opt, idx) => {
            const selected = opt.value === value;
            const highlighted = idx === activeIndex;
            return (
              <button
                key={opt.value}
                type="button"
                role="option"
                aria-selected={selected}
                onMouseEnter={() => setActiveIndex(idx)}
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
                className={`flex w-full items-center justify-between gap-3 rounded-md px-2.5 py-1.5 text-left text-[12px] transition-colors cursor-pointer whitespace-nowrap ${
                  highlighted
                    ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                <span className={selected ? "font-semibold text-[var(--text-primary)]" : ""}>
                  {opt.label}
                </span>
                <span className="flex items-center gap-1.5 shrink-0">
                  {opt.hint && (
                    <span className="font-mono text-[10.5px] text-[var(--text-muted)]">
                      {opt.hint}
                    </span>
                  )}
                  {selected && (
                    <Check
                      className="h-3.5 w-3.5"
                      style={{ color: "var(--accent-text)" }}
                    />
                  )}
                </span>
              </button>
            );
          })}
        </div>
      )}
    </div>
  );
}

/* ============================================================================
   CheckboxField
   ============================================================================ */

interface CheckboxFieldProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
}

export function CheckboxField({
  checked,
  onChange,
  label,
}: CheckboxFieldProps) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={checked}
      onClick={() => onChange(!checked)}
      className="inline-flex items-center gap-2 text-[12.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors cursor-pointer text-left"
    >
      <span
        aria-hidden="true"
        className="flex h-4 w-4 shrink-0 items-center justify-center rounded-[4px] border transition-colors"
        style={{
          backgroundColor: checked ? "var(--accent)" : "var(--bg-recessed)",
          borderColor: checked ? "var(--accent)" : "var(--border-strong)",
          color: "var(--accent-fg)",
        }}
      >
        {checked && <Check className="h-3 w-3 stroke-[3]" />}
      </span>
      <span>{label}</span>
    </button>
  );
}

/* ============================================================================
   StatusPill & Keycap & InlineBanner
   ============================================================================ */

type PillTone = "accent" | "ok" | "warn" | "err" | "neutral";

interface StatusPillProps {
  children: ReactNode;
  tone?: PillTone;
  className?: string;
}

export function StatusPill({
  children,
  tone = "neutral",
  className = "",
}: StatusPillProps) {
  const styles: Record<PillTone, React.CSSProperties> = {
    accent: {
      backgroundColor: "var(--accent-soft)",
      borderColor: "var(--accent-border)",
      color: "var(--accent-text)",
    },
    ok: {
      backgroundColor: "var(--status-ok-bg)",
      borderColor: "var(--status-ok-border)",
      color: "var(--status-ok)",
    },
    warn: {
      backgroundColor: "var(--status-warn-bg)",
      borderColor: "var(--status-warn-border)",
      color: "var(--status-warn)",
    },
    err: {
      backgroundColor: "var(--status-err-bg)",
      borderColor: "var(--status-err-border)",
      color: "var(--status-err)",
    },
    neutral: {
      backgroundColor: "var(--bg-elevated)",
      borderColor: "var(--border-default)",
      color: "var(--text-secondary)",
    },
  };

  return (
    <span
      className={`inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[11px] font-medium leading-tight ${className}`}
      style={styles[tone]}
    >
      {children}
    </span>
  );
}

export function Keycap({
  children,
  className = "",
}: {
  children: ReactNode;
  className?: string;
}) {
  return <kbd className={`kbd-cap font-mono ${className}`}>{children}</kbd>;
}

interface InlineBannerProps {
  tone: "accent" | "ok" | "warn" | "err";
  children: ReactNode;
  rightSlot?: ReactNode;
}

export function InlineBanner({ tone, children, rightSlot }: InlineBannerProps) {
  const map: Record<InlineBannerProps["tone"], React.CSSProperties> = {
    accent: {
      backgroundColor: "var(--accent-soft)",
      borderColor: "var(--accent-border)",
      color: "var(--text-primary)",
    },
    ok: {
      backgroundColor: "var(--status-ok-bg)",
      borderColor: "var(--status-ok-border)",
      color: "var(--status-ok)",
    },
    warn: {
      backgroundColor: "var(--status-warn-bg)",
      borderColor: "var(--status-warn-border)",
      color: "var(--status-warn)",
    },
    err: {
      backgroundColor: "var(--status-err-bg)",
      borderColor: "var(--status-err-border)",
      color: "var(--status-err)",
    },
  };

  return (
    <div
      className="flex flex-wrap items-center justify-between gap-3 rounded-xl border px-3.5 py-2.5 text-[12.5px] leading-relaxed"
      style={map[tone]}
    >
      <div className="min-w-0 flex-1">{children}</div>
      {rightSlot && <div className="shrink-0">{rightSlot}</div>}
    </div>
  );
}
