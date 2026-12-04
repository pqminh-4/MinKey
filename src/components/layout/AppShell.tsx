import { useEffect, useState, type ReactNode } from "react";
import { motion } from "framer-motion";
import {
  Activity,
  AlertTriangle,
  AppWindow,
  ArrowUpCircle,
  Code2,
  Cpu,
  FolderCog,
  Keyboard,
  Minus,
  Moon,
  Power,
  Search,
  Sparkles,
  Square,
  Sun,
  X,
} from "lucide-react";
import { minkeyApi } from "../../api";
import { useLiveTelemetry } from "../../stores/liveTelemetry";
import { MinKeyLogo } from "../ui/MinKeyLogo";
import type { AppSnapshot, NavTabId, UpdateInfo } from "../../types";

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
  onSwitchProfile: (id: string) => void;
  children: ReactNode;
}

const NAV_ITEMS: Array<{
  id: NavTabId;
  label: string;
  sub: string;
  icon: typeof Cpu;
}> = [
  {
    id: "overview",
    label: "Trung tâm & Sandbox",
    sub: "Trạng thái & Soi âm tiết",
    icon: Cpu,
  },
  {
    id: "engine",
    label: "Bộ gõ & Chính tả",
    sub: "Telex, VNI, Đặt dấu",
    icon: Keyboard,
  },
  {
    id: "per-app",
    label: "Smart Per-App",
    sub: "Từng phần mềm & Game",
    icon: AppWindow,
  },
  {
    id: "snippets",
    label: "Dynamic Snippets",
    sub: "Gõ tắt biến động",
    icon: Code2,
  },
  {
    id: "ai",
    label: "AI Inline Assistant",
    sub: "Sửa câu & Dịch tại chỗ",
    icon: Sparkles,
  },
  {
    id: "toolkit",
    label: "Công cụ & Hồ sơ",
    sub: "Chuyển mã & Đồng bộ",
    icon: FolderCog,
  },
];

/** Isolated subscriber so high-frequency keystroke latency never re-renders AppShell or tabs! */
function HeaderLatencyBadge({ fallbackUs }: { fallbackUs: number }) {
  const { latencyUs } = useLiveTelemetry();
  const measured = latencyUs || fallbackUs;
  return (
    <div className="hidden md:flex items-center gap-1.5 rounded-full border border-emerald-400/20 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] text-emerald-300">
      <Activity className="h-3 w-3" />
      <span className="font-mono">{measured > 0 ? `${measured} µs` : "—"}</span>
    </div>
  );
}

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
  onSwitchProfile,
  children,
}: AppShellProps) {
  const [isMaximized, setIsMaximized] = useState(false);
  const isVi = snapshot.engine.vietnamese_enabled;
  const isLight = snapshot.ui_theme === "light";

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

  const quickToggleKeycap = snapshot.platform.alt_z_toggle
    ? "Alt Z"
    : snapshot.platform.ctrl_shift_toggle
      ? "Ctrl ⇧"
      : "Tray";

  return (
    <div
      className={`relative flex h-screen w-screen flex-col overflow-hidden border border-white/[0.12] glass-shell select-none ${
        isMaximized ? "rounded-none" : "rounded-2xl"
      }`}
    >
      {/* Ambient Aurora background glows */}
      <div className="pointer-events-none absolute -top-28 -left-24 h-72 w-72 rounded-full bg-indigo-600/20 blur-[95px]" />
      <div className="pointer-events-none absolute -bottom-32 right-12 h-80 w-80 rounded-full bg-cyan-500/15 blur-[105px]" />

      {/* Custom Frameless Glass Titlebar */}
      <header
        data-tauri-drag-region
        className="relative z-10 flex h-12 shrink-0 items-center justify-between border-b border-white/[0.08] bg-black/20 px-4"
      >
        <div
          data-tauri-drag-region
          className="flex items-center gap-3 min-w-0"
        >
          <MinKeyLogo
            size={28}
            className="drop-shadow-[0_0_12px_rgba(99,102,241,0.45)]"
          />
          <div data-tauri-drag-region className="flex items-center gap-2">
            <span className="text-sm font-semibold tracking-tight text-white">
              MinKey
            </span>
            <span className="rounded-md bg-white/[0.06] border border-white/10 px-1.5 py-0.5 font-mono text-[10px] text-cyan-300">
              v{snapshot.app_version}
            </span>
            <span className="hidden lg:inline-flex items-center gap-1 rounded-md border border-indigo-400/20 bg-indigo-500/10 px-2 py-0.5 text-[10px] font-medium text-indigo-200">
              by Quốc Minh
            </span>
          </div>

          {pendingUpdate ? (
            <button
              type="button"
              onClick={onOpenUpdateModal}
              className="flex items-center gap-1.5 rounded-full border border-cyan-400/45 bg-gradient-to-r from-indigo-500/25 to-cyan-500/20 px-2.5 py-0.5 text-[11px] font-semibold text-cyan-200 shadow-[0_0_16px_rgba(6,182,212,0.22)] hover:brightness-110 transition-all cursor-pointer"
            >
              <ArrowUpCircle className="h-3.5 w-3.5 text-cyan-300" />
              <span>Bản mới v{pendingUpdate.latest_version}</span>
            </button>
          ) : (
            <HeaderLatencyBadge fallbackUs={snapshot.last_latency_us} />
          )}
        </div>

        {/* Center Command Bar Trigger */}
        <button
          type="button"
          onClick={onOpenPalette}
          className="hidden sm:flex items-center gap-3 rounded-xl border border-white/10 bg-white/[0.04] px-3.5 py-1.5 text-xs text-slate-300 transition-all hover:border-indigo-400/40 hover:bg-white/[0.07] cursor-pointer"
        >
          <Search className="h-3.5 w-3.5 text-slate-400" />
          <span>Tìm nhanh cài đặt & lệnh...</span>
          <kbd className="kbd-cap">Ctrl K</kbd>
        </button>

        {/* Right Theme Switcher, Profile Pill & Native Window Controls */}
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onToggleTheme}
            title={
              isLight
                ? "Chuyển sang giao diện Tối (Dark Glass)"
                : "Chuyển sang giao diện Sáng (Light Glass)"
            }
            aria-label="Chuyển đổi giao diện Sáng / Tối"
            className="flex h-7 w-7 items-center justify-center rounded-lg border border-white/10 bg-white/[0.04] text-slate-300 hover:border-cyan-400/40 hover:text-cyan-300 transition-colors cursor-pointer"
          >
            {isLight ? (
              <Moon className="h-3.5 w-3.5 text-indigo-600" />
            ) : (
              <Sun className="h-3.5 w-3.5 text-amber-300" />
            )}
          </button>

          <select
            value={snapshot.active_profile_id}
            onChange={(e) => onSwitchProfile(e.target.value)}
            aria-label="Chọn hồ sơ cấu hình"
            className="rounded-lg border border-white/10 bg-slate-900/80 px-2.5 py-1 text-xs text-slate-200 focus:border-cyan-400 focus:outline-none cursor-pointer"
          >
            {snapshot.profiles.map((p) => (
              <option key={p.id} value={p.id} className="bg-slate-900 text-white">
                {p.name}
              </option>
            ))}
          </select>

          <div className="ml-1 flex items-center gap-0.5">
            <button
              type="button"
              onClick={() => minkeyApi.minimizeWindow()}
              title="Thu nhỏ"
              aria-label="Thu nhỏ cửa sổ"
              className="flex h-7 w-8 items-center justify-center rounded-lg text-slate-400 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
            >
              <Minus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => minkeyApi.toggleMaximizeWindow()}
              title="Phóng to / Khôi phục"
              aria-label="Phóng to hoặc khôi phục cửa sổ"
              className="flex h-7 w-8 items-center justify-center rounded-lg text-slate-400 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
            >
              <Square className="h-3 w-3" />
            </button>
            <button
              type="button"
              onClick={() => minkeyApi.closeToTray()}
              title="Ẩn xuống khay hệ thống (MinKey vẫn tiếp tục gõ)"
              aria-label="Ẩn xuống khay hệ thống"
              className="btn-close-window flex h-7 w-8 items-center justify-center rounded-lg text-slate-400 hover:bg-rose-500/80 hover:text-white transition-colors cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>
      </header>

      {/* Main Layout Body */}
      <div className="relative z-10 flex flex-1 min-h-0">
        {/* Left Navigation Rail */}
        <aside className="flex w-60 shrink-0 flex-col justify-between border-r border-white/[0.08] bg-black/15 p-3">
          <nav className="space-y-1">
            {NAV_ITEMS.map((item) => {
              const Icon = item.icon;
              const active = activeTab === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => onSelectTab(item.id)}
                  className={`relative flex w-full items-center gap-3 rounded-xl px-3 py-2.5 text-left transition-colors cursor-pointer ${
                    active
                      ? "text-white"
                      : "text-slate-400 hover:bg-white/[0.04] hover:text-slate-200"
                  }`}
                >
                  {active && (
                    <motion.div
                      layoutId="minkey-active-nav"
                      transition={{
                        type: "spring",
                        stiffness: 420,
                        damping: 32,
                      }}
                      className="absolute inset-0 rounded-xl border border-indigo-400/30 bg-gradient-to-r from-indigo-500/20 via-indigo-500/10 to-cyan-500/10 shadow-[inset_0_1px_0_rgba(255,255,255,0.1)]"
                    />
                  )}
                  <Icon
                    className={`relative z-10 h-4 w-4 shrink-0 ${
                      active ? "text-cyan-300" : "text-slate-400"
                    }`}
                  />
                  <div className="relative z-10 min-w-0">
                    <div className="truncate text-xs font-semibold">
                      {item.label}
                    </div>
                    <div className="truncate text-[10px] text-slate-400">
                      {item.sub}
                    </div>
                  </div>
                </button>
              );
            })}
          </nav>

          {/* Bottom Live Mode Switcher & Quit Card */}
          <div className="space-y-2 pt-3 border-t border-white/[0.08]">
            <button
              type="button"
              onClick={onToggleVi}
              className={`flex w-full items-center justify-between rounded-xl border px-3.5 py-2.5 transition-all cursor-pointer ${
                isVi
                  ? "border-cyan-400/35 bg-gradient-to-r from-indigo-600/25 to-cyan-500/20 text-white shadow-[0_0_24px_rgba(6,182,212,0.14)]"
                  : "border-white/10 bg-white/[0.03] text-slate-300 hover:bg-white/[0.06]"
              }`}
            >
              <div className="flex items-center gap-2.5">
                <span
                  className={`flex h-6 w-6 items-center justify-center rounded-md font-mono text-xs font-bold ${
                    isVi
                      ? "bg-cyan-400 text-slate-950"
                      : "badge-en-neutral"
                  }`}
                >
                  {isVi ? "V" : "E"}
                </span>
                <div className="text-left">
                  <div className="text-xs font-semibold">
                    {isVi ? "Tiếng Việt" : "Tiếng Anh"}
                  </div>
                  <div className="text-[10px] text-slate-400 uppercase font-mono">
                    {snapshot.engine.input_method}
                  </div>
                </div>
              </div>
              <kbd className="kbd-cap">{quickToggleKeycap}</kbd>
            </button>

            <button
              type="button"
              onClick={() => minkeyApi.quitApp()}
              className="flex w-full items-center justify-center gap-2 rounded-lg py-1.5 text-[11px] text-slate-400 hover:bg-rose-500/15 hover:text-rose-300 transition-colors cursor-pointer"
            >
              <Power className="h-3.5 w-3.5" />
              <span>Thoát hoàn toàn MinKey</span>
            </button>

            <div className="flex items-center justify-between px-1 pt-1 text-[10px] text-slate-500">
              <span>Tác giả</span>
              <span className="author-gradient-text font-semibold">
                Quốc Minh
              </span>
            </div>
          </div>
        </aside>

        {/* Main Content Viewport */}
        <main className="flex-1 overflow-y-auto p-6 select-text">
          <div className="mx-auto max-w-4xl">
            {errorBanner && (
              <div className="mb-4 flex items-start justify-between gap-3 rounded-xl border border-rose-400/35 bg-rose-500/15 px-4 py-2.5 text-xs text-rose-200 leading-relaxed">
                <div className="flex items-start gap-2">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-rose-300" />
                  <span>{errorBanner}</span>
                </div>
                <button
                  type="button"
                  onClick={onDismissError}
                  aria-label="Đóng thông báo lỗi"
                  className="shrink-0 rounded-md p-0.5 text-rose-300 hover:bg-rose-500/20 cursor-pointer"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            )}

            <motion.div
              key={activeTab}
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ duration: 0.18, ease: "easeOut" }}
            >
              {children}
            </motion.div>
          </div>
        </main>
      </div>
    </div>
  );
}
