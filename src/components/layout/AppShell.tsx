import { useEffect, useRef, useState, type ReactNode } from "react";
import {
  AlertTriangle,
  AppWindow,
  ArrowUpCircle,
  Check,
  Code2,
  Cpu,
  Feather,
  FolderCog,
  Gauge,
  Keyboard,
  Minus,
  Moon,
  Power,
  Search,
  SlidersHorizontal,
  Sparkles,
  Square,
  Sun,
  X,
} from "lucide-react";
import { minkeyApi } from "../../api";
import { MinKeyLogo } from "../ui/MinKeyLogo";
import { Keycap, SelectField } from "../ui/Primitives";
import type {
  AppSnapshot,
  NavTabId,
  PerformanceMode,
  UpdateInfo,
} from "../../types";

interface AppShellProps {
  snapshot: AppSnapshot;
  pendingUpdate: UpdateInfo | null;
  activeTab: NavTabId;
  errorBanner: string | null;
  onDismissError: () => void;
  onSelectTab: (tab: NavTabId) => void;
  onOpenPalette: () => void;
  onOpenUpdateModal: () => void;
  onToggleVi: () => void;
  onToggleTheme: () => void;
  onChangePerformanceMode: (mode: PerformanceMode) => void;
  onSwitchProfile: (id: string) => void;
  children: ReactNode;
}

const CORE_NAV_ITEMS: Array<{
  id: NavTabId;
  label: string;
  icon: typeof Cpu;
}> = [
  { id: "overview", label: "Tổng quan", icon: Cpu },
  { id: "engine", label: "Bộ gõ & Chính tả", icon: Keyboard },
  { id: "per-app", label: "Smart Per-App", icon: AppWindow },
  { id: "snippets", label: "Gõ tắt (Snippets)", icon: Code2 },
  { id: "ai", label: "Trợ lý AI", icon: Sparkles },
];

const SYSTEM_NAV_ITEMS: Array<{
  id: NavTabId;
  label: string;
  icon: typeof Cpu;
}> = [
  { id: "toolkit", label: "Chuyển mã & Hồ sơ", icon: FolderCog },
  { id: "settings", label: "Giao diện & Hiệu năng", icon: SlidersHorizontal },
];

const PERF_MENU_OPTIONS: Array<{
  id: PerformanceMode;
  label: string;
  desc: string;
  icon: typeof Gauge;
}> = [
  {
    id: "auto",
    label: "Tự động theo máy",
    desc: "Tự chọn theo RAM, CPU & Windows",
    icon: Gauge,
  },
  {
    id: "quality",
    label: "Đẹp đầy đủ",
    desc: "Kính Mica, hiệu ứng mượt, HUD 60fps",
    icon: Sparkles,
  },
  {
    id: "lite",
    label: "Siêu nhẹ (Máy yếu)",
    desc: "Nền đặc 0% blur, 0ms animation, tiết kiệm GPU/RAM",
    icon: Feather,
  },
];

export function AppShell({
  snapshot,
  pendingUpdate,
  activeTab,
  errorBanner,
  onDismissError,
  onSelectTab,
  onOpenPalette,
  onOpenUpdateModal,
  onToggleVi,
  onToggleTheme,
  onChangePerformanceMode,
  onSwitchProfile,
  children,
}: AppShellProps) {
  const [isMaximized, setIsMaximized] = useState(false);
  const [perfMenuOpen, setPerfMenuOpen] = useState(false);
  const perfMenuRef = useRef<HTMLDivElement | null>(null);

  const isVi = snapshot.engine.vietnamese_enabled;
  const isLight = snapshot.ui_theme === "light";
  const isLite = snapshot.effective_performance_mode === "lite";

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    const syncMaximized = () => {
      void minkeyApi.isWindowMaximized().then((m) => {
        if (!disposed) setIsMaximized(m);
      });
    };
    syncMaximized();
    void minkeyApi.onWindowResized(syncMaximized).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });

    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    if (!perfMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (
        perfMenuRef.current &&
        !perfMenuRef.current.contains(e.target as Node)
      ) {
        setPerfMenuOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") setPerfMenuOpen(false);
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [perfMenuOpen]);

  const quickToggleKeycap = snapshot.platform.alt_z_toggle
    ? "Alt Z"
    : snapshot.platform.ctrl_shift_toggle
      ? "Ctrl ⇧"
      : "Tray";

  const perfButtonLabel =
    snapshot.performance_mode === "lite"
      ? "Siêu nhẹ"
      : snapshot.performance_mode === "quality"
        ? "Đẹp đầy đủ"
        : isLite
          ? "Tự động · Nhẹ"
          : "Tự động";

  const renderNavItem = (item: {
    id: NavTabId;
    label: string;
    icon: typeof Cpu;
  }) => {
    const Icon = item.icon;
    const active = activeTab === item.id;
    return (
      <button
        key={item.id}
        type="button"
        onClick={() => onSelectTab(item.id)}
        className={`relative flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-[13px] transition-colors cursor-pointer ${
          active
            ? "bg-[var(--bg-surface)] text-[var(--text-primary)] font-semibold border border-[var(--border-subtle)]"
            : "border border-transparent text-[var(--text-secondary)] font-medium hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
        }`}
      >
        {active && (
          <span
            aria-hidden="true"
            className="absolute left-0 top-1.5 bottom-1.5 w-[3px] rounded-full"
            style={{ backgroundColor: "var(--accent)" }}
          />
        )}
        <Icon
          className="h-4 w-4 shrink-0"
          style={{
            color: active ? "var(--accent-text)" : "var(--text-muted)",
          }}
        />
        <span className="truncate">{item.label}</span>
      </button>
    );
  };

  return (
    <div
      className={`relative flex h-screen w-screen flex-col overflow-hidden app-shell select-none ${
        isMaximized ? "rounded-none border-0" : "rounded-xl"
      }`}
    >
      {/* Frameless Fluent Titlebar */}
      <header
        data-tauri-drag-region
        className="relative z-20 flex h-11 shrink-0 items-center justify-between gap-3 border-b border-[var(--border-subtle)] app-chrome pl-3.5 pr-2"
      >
        {/* Left Brand & Update Pill */}
        <div
          data-tauri-drag-region
          className="flex items-center gap-2.5 min-w-0"
        >
          <MinKeyLogo size={22} lite={isLite} />
          <span
            data-tauri-drag-region
            className="text-[13.5px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]"
          >
            MinKey
          </span>
          <span className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-elevated)] px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--text-muted)]">
            v{snapshot.app_version}
          </span>

          {pendingUpdate && (
            <button
              type="button"
              onClick={onOpenUpdateModal}
              className="flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] font-semibold transition-colors hover:brightness-110 cursor-pointer"
              style={{
                backgroundColor: "var(--accent-soft)",
                borderColor: "var(--accent-border)",
                color: "var(--accent-text)",
              }}
            >
              <ArrowUpCircle className="h-3.5 w-3.5" />
              <span>v{pendingUpdate.latest_version}</span>
            </button>
          )}
        </div>

        {/* Center Command Bar Trigger */}
        <button
          type="button"
          onClick={onOpenPalette}
          className="hidden sm:flex h-7.5 w-64 lg:w-76 items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-recessed)] px-2.5 text-[12px] text-[var(--text-muted)] hover:border-[var(--border-strong)] hover:text-[var(--text-secondary)] transition-colors cursor-pointer"
        >
          <span className="flex items-center gap-2 truncate">
            <Search className="h-3.5 w-3.5 shrink-0" />
            <span className="truncate">Tìm nhanh cài đặt & lệnh...</span>
          </span>
          <Keycap>Ctrl K</Keycap>
        </button>

        {/* Right Controls: Performance Quick Switcher, Theme, Profile, Window Chrome */}
        <div className="flex items-center gap-1.5">
          {/* 1-Click Performance Mode Popover */}
          <div ref={perfMenuRef} className="relative">
            <button
              type="button"
              onClick={() => setPerfMenuOpen((prev) => !prev)}
              title={`Hiệu năng: ${perfButtonLabel} (Đang chạy: ${
                isLite ? "Siêu nhẹ" : "Đẹp đầy đủ"
              })`}
              aria-expanded={perfMenuOpen}
              aria-label="Chuyển đổi chế độ hiệu năng"
              className="flex h-7.5 items-center gap-1.5 rounded-lg border px-2 text-[11.5px] font-medium transition-colors cursor-pointer"
              style={
                isLite
                  ? {
                      backgroundColor: "var(--status-ok-bg)",
                      borderColor: "var(--status-ok-border)",
                      color: "var(--status-ok)",
                    }
                  : {
                      backgroundColor: "var(--bg-recessed)",
                      borderColor: "var(--border-subtle)",
                      color: "var(--text-secondary)",
                    }
              }
            >
              {isLite ? (
                <Feather className="h-3.5 w-3.5 shrink-0" />
              ) : (
                <Sparkles className="h-3.5 w-3.5 shrink-0" />
              )}
              <span className="hidden md:inline">{perfButtonLabel}</span>
            </button>

            {perfMenuOpen && (
              <div className="surface-overlay mk-fade-in absolute right-0 top-9 z-40 w-68 rounded-xl p-1.5">
                <div className="px-2.5 py-1.5 text-[11px] font-semibold text-[var(--text-muted)]">
                  Chế độ hiệu năng & đồ hoạ
                </div>
                {PERF_MENU_OPTIONS.map((opt) => {
                  const Icon = opt.icon;
                  const active = snapshot.performance_mode === opt.id;
                  return (
                    <button
                      key={opt.id}
                      type="button"
                      onClick={() => {
                        onChangePerformanceMode(opt.id);
                        setPerfMenuOpen(false);
                      }}
                      className={`flex w-full items-start justify-between gap-2.5 rounded-lg px-2.5 py-2 text-left transition-colors cursor-pointer ${
                        active
                          ? "bg-[var(--bg-elevated)]"
                          : "hover:bg-[var(--bg-surface-hover)]"
                      }`}
                    >
                      <div className="flex items-start gap-2.5 min-w-0">
                        <Icon
                          className="mt-0.5 h-3.5 w-3.5 shrink-0"
                          style={{
                            color: active
                              ? "var(--accent-text)"
                              : "var(--text-muted)",
                          }}
                        />
                        <div className="min-w-0">
                          <div className="text-[12px] font-semibold text-[var(--text-primary)]">
                            {opt.label}
                          </div>
                          <div className="text-[11px] text-[var(--text-muted)] leading-snug">
                            {opt.desc}
                          </div>
                        </div>
                      </div>
                      {active && (
                        <Check
                          className="mt-0.5 h-3.5 w-3.5 shrink-0"
                          style={{ color: "var(--accent-text)" }}
                        />
                      )}
                    </button>
                  );
                })}
                <div className="mt-1 border-t border-[var(--border-subtle)] px-2.5 pt-1.5 pb-1 text-[10.5px] text-[var(--text-muted)]">
                  {snapshot.hardware_profile.recommendation_reason}
                </div>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={onToggleTheme}
            title={
              isLight
                ? "Chuyển sang giao diện Tối"
                : "Chuyển sang giao diện Sáng"
            }
            aria-label="Chuyển đổi giao diện Sáng / Tối"
            className="flex h-7.5 w-7.5 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-recessed)] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
          >
            {isLight ? (
              <Moon className="h-3.5 w-3.5" />
            ) : (
              <Sun className="h-3.5 w-3.5" />
            )}
          </button>

          <SelectField
            size="sm"
            align="right"
            ariaLabel="Chọn hồ sơ cấu hình"
            className="w-38"
            value={snapshot.active_profile_id}
            onChange={onSwitchProfile}
            options={snapshot.profiles.map((p) => ({
              value: p.id,
              label: p.name,
            }))}
          />

          <div className="ml-1 flex items-center gap-0.5">
            <button
              type="button"
              onClick={() => minkeyApi.minimizeWindow()}
              title="Thu nhỏ"
              aria-label="Thu nhỏ cửa sổ"
              className="flex h-7.5 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
            >
              <Minus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => minkeyApi.toggleMaximizeWindow()}
              title="Phóng to / Khôi phục"
              aria-label="Phóng to hoặc khôi phục cửa sổ"
              className="flex h-7.5 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
            >
              <Square className="h-3 w-3" />
            </button>
            <button
              type="button"
              onClick={() => minkeyApi.closeToTray()}
              title="Ẩn xuống khay hệ thống (MinKey vẫn tiếp tục gõ)"
              aria-label="Ẩn xuống khay hệ thống"
              className="flex h-7.5 w-8 items-center justify-center rounded-md text-[var(--text-secondary)] hover:bg-[#e11d48] hover:text-white transition-colors cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>
      </header>

      {/* Main Body */}
      <div className="relative z-10 flex flex-1 min-h-0">
        {/* Left Navigation Sidebar */}
        <aside className="flex w-[220px] shrink-0 flex-col justify-between border-r border-[var(--border-subtle)] app-chrome p-2.5">
          <div className="space-y-4 overflow-y-auto">
            <nav className="space-y-0.5" aria-label="Điều hướng chính">
              {CORE_NAV_ITEMS.map(renderNavItem)}
            </nav>

            <div className="border-t border-[var(--border-subtle)] pt-3 space-y-0.5">
              <div className="px-3 pb-1 text-[10.5px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
                Hệ thống
              </div>
              {SYSTEM_NAV_ITEMS.map(renderNavItem)}
            </div>
          </div>

          {/* Bottom Mode Switcher & Subtle Footer */}
          <div className="space-y-2 pt-2.5 border-t border-[var(--border-subtle)]">
            <button
              type="button"
              onClick={onToggleVi}
              className="flex w-full items-center justify-between rounded-xl border px-3 py-2.5 transition-colors cursor-pointer"
              style={
                isVi
                  ? {
                      backgroundColor: "var(--accent-soft)",
                      borderColor: "var(--accent-border)",
                    }
                  : {
                      backgroundColor: "var(--bg-surface)",
                      borderColor: "var(--border-subtle)",
                    }
              }
            >
              <div className="flex items-center gap-2.5 min-w-0">
                <span
                  className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg font-mono text-xs font-bold"
                  style={
                    isVi
                      ? {
                          backgroundColor: "var(--accent)",
                          color: "var(--accent-fg)",
                        }
                      : {
                          backgroundColor: "var(--bg-elevated)",
                          color: "var(--text-secondary)",
                        }
                  }
                >
                  {isVi ? "V" : "E"}
                </span>
                <div className="text-left min-w-0">
                  <div className="truncate text-[12.5px] font-semibold text-[var(--text-primary)] leading-tight">
                    {isVi ? "Tiếng Việt" : "Tiếng Anh"}
                  </div>
                  <div className="text-[10.5px] uppercase font-mono text-[var(--text-muted)]">
                    {snapshot.engine.input_method.replace("_", " ")}
                  </div>
                </div>
              </div>
              <Keycap>{quickToggleKeycap}</Keycap>
            </button>

            <div className="flex items-center justify-between px-1.5 pt-0.5">
              <span className="text-[11px] text-[var(--text-muted)]">
                by{" "}
                <span className="font-semibold text-[var(--text-secondary)]">
                  Quốc Minh
                </span>
              </span>
              <button
                type="button"
                onClick={() => minkeyApi.quitApp()}
                title="Thoát hoàn toàn MinKey (gỡ Hook bàn phím)"
                aria-label="Thoát hoàn toàn MinKey"
                className="flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium text-[var(--text-muted)] hover:bg-[var(--status-err-bg)] hover:text-[var(--status-err)] transition-colors cursor-pointer"
              >
                <Power className="h-3 w-3" />
                <span>Thoát</span>
              </button>
            </div>
          </div>
        </aside>

        {/* Main Viewport */}
        <main className="flex-1 overflow-y-auto px-6 py-5 select-text">
          <div className="mx-auto max-w-[880px]">
            {errorBanner && (
              <div
                className="mb-4 flex items-start justify-between gap-3 rounded-xl border px-3.5 py-2.5 text-[12.5px] leading-relaxed"
                style={{
                  backgroundColor: "var(--status-err-bg)",
                  borderColor: "var(--status-err-border)",
                  color: "var(--status-err)",
                }}
              >
                <div className="flex items-start gap-2">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
                  <span>{errorBanner}</span>
                </div>
                <button
                  type="button"
                  onClick={onDismissError}
                  aria-label="Đóng thông báo lỗi"
                  className="shrink-0 rounded-md p-0.5 hover:opacity-80 cursor-pointer"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            )}

            <div key={activeTab} className="mk-view-in">
              {children}
            </div>
          </div>
        </main>
      </div>
    </div>
  );
}
