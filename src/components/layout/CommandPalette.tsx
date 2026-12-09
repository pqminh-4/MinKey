import { useEffect, useMemo, useRef, useState } from "react";
import {
  Command,
  Cpu,
  Feather,
  FileCode2,
  Gauge,
  Keyboard,
  Layers,
  Moon,
  Power,
  RefreshCw,
  Search,
  SlidersHorizontal,
  Sparkles,
  Sun,
  Zap,
} from "lucide-react";
import { Keycap } from "../ui/Primitives";
import type {
  AppSnapshot,
  InputMethod,
  NavTabId,
  PerformanceMode,
} from "../../types";

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  snapshot: AppSnapshot;
  onNavigate: (tab: NavTabId) => void;
  onToggleVietnamese: () => void;
  onToggleTheme: () => void;
  onChangePerformanceMode: (mode: PerformanceMode) => void;
  onSelectMethod: (method: InputMethod) => void;
  onReinstallHook: () => void;
  onQuit: () => void;
}

interface PaletteItem {
  id: string;
  label: string;
  hint: string;
  icon: typeof Zap;
  action: () => void;
}

export function CommandPalette({
  open,
  onClose,
  snapshot,
  onNavigate,
  onToggleVietnamese,
  onToggleTheme,
  onChangePerformanceMode,
  onSelectMethod,
  onReinstallHook,
  onQuit,
}: CommandPaletteProps) {
  const [query, setQuery] = useState("");
  const [selectedIdx, setSelectedIdx] = useState(0);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);

  useEffect(() => {
    if (open) {
      setQuery("");
      setSelectedIdx(0);
    }
  }, [open]);

  const isLight = snapshot.ui_theme === "light";

  const toggleShortcutHint = useMemo(() => {
    const parts: string[] = [];
    if (snapshot.platform.ctrl_shift_toggle) parts.push("Ctrl + Shift");
    if (snapshot.platform.alt_z_toggle) parts.push("Alt + Z");
    return parts.length > 0 ? parts.join(" / ") : "Tray";
  }, [snapshot.platform.alt_z_toggle, snapshot.platform.ctrl_shift_toggle]);

  const items = useMemo<PaletteItem[]>(
    () => [
      {
        id: "toggle-vi",
        label: snapshot.engine.vietnamese_enabled
          ? "Chuyển sang chế độ Tiếng Anh (EN)"
          : "Bật chế độ gõ Tiếng Việt (VI)",
        hint: toggleShortcutHint,
        icon: Zap,
        action: onToggleVietnamese,
      },
      {
        id: "perf-lite",
        label: "Bật Chế độ Siêu nhẹ cho Máy cấu hình yếu (Lite Mode)",
        hint: "Hiệu năng",
        icon: Feather,
        action: () => onChangePerformanceMode("lite"),
      },
      {
        id: "perf-quality",
        label: "Bật Chế độ Đẹp đầy đủ (Mica & Hiệu ứng mượt)",
        hint: "Hiệu năng",
        icon: Sparkles,
        action: () => onChangePerformanceMode("quality"),
      },
      {
        id: "perf-auto",
        label: "Đặt Hiệu năng về Tự động theo cấu hình máy",
        hint: "Hiệu năng",
        icon: Gauge,
        action: () => onChangePerformanceMode("auto"),
      },
      {
        id: "toggle-theme",
        label: isLight
          ? "Chuyển sang giao diện Tối (Obsidian Graphite)"
          : "Chuyển sang giao diện Sáng (Porcelain Studio)",
        hint: "Giao diện",
        icon: isLight ? Moon : Sun,
        action: onToggleTheme,
      },
      {
        id: "method-telex",
        label: "Đổi sang kiểu gõ Telex",
        hint: "Kiểu gõ",
        icon: Keyboard,
        action: () => onSelectMethod("telex"),
      },
      {
        id: "method-simple-telex",
        label: "Đổi sang kiểu gõ Simple Telex",
        hint: "Kiểu gõ",
        icon: Keyboard,
        action: () => onSelectMethod("simple_telex"),
      },
      {
        id: "method-vni",
        label: "Đổi sang kiểu gõ VNI",
        hint: "Kiểu gõ",
        icon: Keyboard,
        action: () => onSelectMethod("vni"),
      },
      {
        id: "method-viqr",
        label: "Đổi sang kiểu gõ VIQR",
        hint: "Kiểu gõ",
        icon: Keyboard,
        action: () => onSelectMethod("viqr"),
      },
      {
        id: "method-custom",
        label: "Đổi sang kiểu gõ Tự định nghĩa (Custom)",
        hint: "Kiểu gõ",
        icon: Keyboard,
        action: () => onSelectMethod("custom"),
      },
      {
        id: "nav-overview",
        label: "Mở Tổng quan & Gõ thử Trực tiếp",
        hint: "Điều hướng",
        icon: Cpu,
        action: () => onNavigate("overview"),
      },
      {
        id: "nav-engine",
        label: "Cấu hình Bộ gõ, Đặt dấu & Khôi phục Tiếng Anh",
        hint: "Điều hướng",
        icon: Keyboard,
        action: () => onNavigate("engine"),
      },
      {
        id: "nav-perapp",
        label: "Quản lý Smart Per-App & Game Mode",
        hint: "Điều hướng",
        icon: Layers,
        action: () => onNavigate("per-app"),
      },
      {
        id: "nav-snippets",
        label: "Mở Kho Gõ tắt Động (Snippets)",
        hint: "Điều hướng",
        icon: FileCode2,
        action: () => onNavigate("snippets"),
      },
      {
        id: "nav-ai",
        label: "Cấu hình Trợ lý AI Tại chỗ",
        hint: "Điều hướng",
        icon: Sparkles,
        action: () => onNavigate("ai"),
      },
      {
        id: "nav-toolkit",
        label: "Chuyển mã Văn bản & Quản lý Hồ sơ",
        hint: "Điều hướng",
        icon: Command,
        action: () => onNavigate("toolkit"),
      },
      {
        id: "nav-settings",
        label: "Mở Giao diện, Màu nhấn & Chế độ Máy yếu",
        hint: "Hệ thống",
        icon: SlidersHorizontal,
        action: () => onNavigate("settings"),
      },
      {
        id: "reinstall-hook",
        label: "Làm mới bộ gõ (Khởi động lại Hook bàn phím)",
        hint: "Khắc phục kẹt phím",
        icon: RefreshCw,
        action: onReinstallHook,
      },
      {
        id: "quit",
        label: "Thoát hoàn toàn MinKey (Gỡ Hook hệ thống)",
        hint: "Exit",
        icon: Power,
        action: onQuit,
      },
    ],
    [
      isLight,
      snapshot.engine.vietnamese_enabled,
      toggleShortcutHint,
      onChangePerformanceMode,
      onNavigate,
      onQuit,
      onReinstallHook,
      onSelectMethod,
      onToggleTheme,
      onToggleVietnamese,
    ]
  );

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    return items.filter(
      (i) =>
        i.label.toLowerCase().includes(q) || i.hint.toLowerCase().includes(q)
    );
  }, [items, query]);

  useEffect(() => {
    setSelectedIdx(0);
  }, [query]);

  useEffect(() => {
    if (open) {
      itemRefs.current[selectedIdx]?.scrollIntoView({ block: "nearest" });
    }
  }, [open, selectedIdx, filtered.length]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        setSelectedIdx((prev) =>
          filtered.length ? (prev + 1) % filtered.length : 0
        );
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setSelectedIdx((prev) =>
          filtered.length ? (prev - 1 + filtered.length) % filtered.length : 0
        );
      } else if (e.key === "Enter" && filtered[selectedIdx]) {
        e.preventDefault();
        filtered[selectedIdx].action();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [filtered, onClose, open, selectedIdx]);

  if (!open) return null;

  return (
    <div
      onClick={onClose}
      className="modal-scrim mk-fade-in fixed inset-0 z-50 flex items-start justify-center pt-20 px-4"
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Bảng lệnh nhanh MinKey"
        onClick={(e) => e.stopPropagation()}
        className="surface-overlay mk-modal-in w-full max-w-xl overflow-hidden rounded-xl"
      >
        <div className="flex items-center gap-3 border-b border-[var(--border-subtle)] px-4 py-3">
          <Search
            className="h-4 w-4 shrink-0"
            style={{ color: "var(--accent-text)" }}
          />
          <input
            autoFocus
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Tìm nhanh lệnh, kiểu gõ, chế độ máy yếu..."
            className="w-full bg-transparent text-[13.5px] text-[var(--text-primary)] placeholder-[var(--text-muted)] focus:outline-none"
          />
          <Keycap>ESC</Keycap>
        </div>

        <div className="max-h-80 overflow-y-auto p-1.5">
          {filtered.length === 0 ? (
            <div className="py-8 text-center text-[12.5px] text-[var(--text-muted)]">
              Không tìm thấy lệnh phù hợp với &ldquo;{query}&rdquo;
            </div>
          ) : (
            filtered.map((item, idx) => {
              const Icon = item.icon;
              const active = idx === selectedIdx;
              return (
                <button
                  key={item.id}
                  ref={(el) => {
                    itemRefs.current[idx] = el;
                  }}
                  type="button"
                  onMouseEnter={() => setSelectedIdx(idx)}
                  onClick={() => {
                    item.action();
                    onClose();
                  }}
                  className={`flex w-full items-center justify-between gap-3 rounded-lg px-3 py-2 text-left text-[12.5px] transition-colors cursor-pointer ${
                    active
                      ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <Icon
                      className="h-4 w-4 shrink-0"
                      style={{
                        color: active
                          ? "var(--accent-text)"
                          : "var(--text-muted)",
                      }}
                    />
                    <span className="truncate font-medium">{item.label}</span>
                  </div>
                  <span className="shrink-0 font-mono text-[11px] text-[var(--text-muted)]">
                    {item.hint}
                  </span>
                </button>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
