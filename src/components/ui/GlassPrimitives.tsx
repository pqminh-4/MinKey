import type { ReactNode } from "react";

interface GlassCardProps {
  children: ReactNode;
  className?: string;
  hover?: boolean;
}

export function GlassCard({
  children,
  className = "",
  hover = false,
}: GlassCardProps) {
  return (
    <div
      className={`glass-card rounded-2xl p-5 ${
        hover ? "glass-card-hover" : ""
      } ${className}`}
    >
      {children}
    </div>
  );
}

interface GlassToggleProps {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  description?: string;
  badge?: string;
}

export function GlassToggle({
  checked,
  onChange,
  label,
  description,
  badge,
}: GlassToggleProps) {
  return (
    <div
      onClick={() => onChange(!checked)}
      role="switch"
      aria-checked={checked}
      tabIndex={0}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onChange(!checked);
        }
      }}
      className="group flex items-center justify-between gap-4 rounded-xl border border-white/[0.06] bg-white/[0.02] px-4 py-3.5 cursor-pointer transition-all hover:border-indigo-500/30 hover:bg-white/[0.04]"
    >
      <div className="min-w-0">
        <div className="flex items-center gap-2">
          <span className="text-sm font-medium text-slate-100 group-hover:text-white transition-colors">
            {label}
          </span>
          {badge && (
            <span className="rounded-full bg-indigo-500/15 border border-indigo-400/25 px-2 py-0.5 text-[10px] font-semibold tracking-wide text-indigo-300 uppercase">
              {badge}
            </span>
          )}
        </div>
        {description && (
          <p className="mt-0.5 text-xs text-slate-400 leading-relaxed">
            {description}
          </p>
        )}
      </div>

      <button
        type="button"
        tabIndex={-1}
        className={`relative inline-flex h-6 w-11 shrink-0 items-center rounded-full border transition-all duration-200 ${
          checked
            ? "bg-gradient-to-r from-indigo-500 to-cyan-500 border-cyan-300/40 shadow-[0_0_16px_rgba(6,182,212,0.35)]"
            : "bg-slate-800/90 border-white/10"
        }`}
      >
        <span
          className={`inline-block h-4 w-4 transform rounded-full bg-white shadow-sm transition-transform duration-200 ${
            checked ? "translate-x-6" : "translate-x-1"
          }`}
        />
      </button>
    </div>
  );
}

interface SectionHeaderProps {
  title: string;
  subtitle: string;
  rightSlot?: ReactNode;
}

export function SectionHeader({
  title,
  subtitle,
  rightSlot,
}: SectionHeaderProps) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-4 mb-6">
      <div>
        <h1 className="text-xl font-semibold tracking-tight text-white">
          {title}
        </h1>
        <p className="mt-1 text-xs text-slate-400">{subtitle}</p>
      </div>
      {rightSlot && <div>{rightSlot}</div>}
    </div>
  );
}
