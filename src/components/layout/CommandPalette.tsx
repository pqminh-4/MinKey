import { useEffect, useMemo, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Command,
  Cpu,
  FileCode2,
  Keyboard,
  Layers,
  Moon,
  Power,
  Search,
  Sparkles,
  Sun,
  Zap,
} from "lucide-react";
import type { AppSnapshot, InputMethod, NavTabId } from "../../types";

interface CommandPaletteProps {
  open: boolean;
  onClose: () => void;
  snapshot: AppSnapshot;
  onNavigate: (tab: NavTabId) => void;
  onToggleVietnamese: () => void;
  onToggleTheme: () => void;
  onSelectMethod: (method: InputMethod) => void;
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
  onSelectMethod,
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
        id: "toggle-theme",
        label: isLight
          ? "Chuyển sang giao diện Tối (Dark Glass)"
          : "Chuyển sang giao diện Sáng (Light Glass)",
        hint: "Giao diện",
        icon: isLight ? Moon : Sun,
        action: onToggleTheme,
      },
      {
        id: "method-telex",
        label: "Đổi sang kiểu gõ Telex",
        hint: "Input Method",
        icon: Keyboard,
        action: () => onSelectMethod("telex"),
      },
      {
        id: "method-simple-telex",
        label: "Đổi sang kiểu gõ Simple Telex",
        hint: "Input Method",
        icon: Keyboard,
        action: () => onSelectMethod("simple_telex"),
      },
      {
        id: "method-vni",
        label: "Đổi sang kiểu gõ VNI",
        hint: "Input Method",
        icon: Keyboard,
        action: () => onSelectMethod("vni"),
      },
      {
        id: "method-viqr",
        label: "Đổi sang kiểu gõ VIQR",
        hint: "Input Method",
        icon: Keyboard,
        action: () => onSelectMethod("viqr"),
      },
      {
        id: "method-custom",
        label: "Đổi sang kiểu gõ Tự định nghĩa (Custom)",
        hint: "Input Method",
        icon: Keyboard,
        action: () => onSelectMethod("custom"),
      },
      {
        id: "nav-overview",
        label: "Mở Trung tâm Điều khiển & Live Sandbox",
        hint: "Tổng quan",
        icon: Cpu,
        action: () => onNavigate("overview"),
      },
      {
        id: "nav-engine",
        label: "Cấu hình Bộ gõ, Đặt dấu & Khôi phục Tiếng Anh",
        hint: "Bộ gõ",
        icon: Keyboard,
        action: () => onNavigate("engine"),
      },
      {
        id: "nav-perapp",
        label: "Quản lý Smart Per-App & Game Mode",
        hint: "Ứng dụng",
        icon: Layers,
        action: () => onNavigate("per-app"),
      },
      {
        id: "nav-snippets",
        label: "Mở Dynamic Snippets Studio (Gõ tắt thông minh)",
        hint: "Snippets",
        icon: FileCode2,
        action: () => onNavigate("snippets"),
      },
      {
        id: "nav-ai",
        label: "Cấu hình AI Inline Assistant (Gemini / ChatGPT / Ollama)",
        hint: "AI",
        icon: Sparkles,
        action: () => onNavigate("ai"),
      },
      {
        id: "nav-toolkit",
        label: "Công cụ Chuyển mã Văn bản & Quản lý Hồ sơ",
        hint: "Toolkit",
        icon: Command,
        action: () => onNavigate("toolkit"),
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
      onNavigate,
      onQuit,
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

  // Global keyboard handler while palette is open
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

  return (
    <AnimatePresence>
      {open && (
        <motion.div
          key="minkey-command-palette"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.14 }}
          onClick={onClose}
          className="fixed inset-0 z-50 flex items-start justify-center bg-black/60 backdrop-blur-sm pt-20 px-4"
        >
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-label="Bảng lệnh nhanh MinKey"
            initial={{ opacity: 0, scale: 0.96, y: -8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: -8 }}
            transition={{ duration: 0.16 }}
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-xl overflow-hidden rounded-2xl border border-white/15 bg-[#0d1322]/95 shadow-2xl"
          >
            <div className="flex items-center gap-3 border-b border-white/10 px-4 py-3.5">
              <Search className="h-4 w-4 text-cyan-400 shrink-0" />
              <input
                autoFocus
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Tìm nhanh lệnh, kiểu gõ, giao diện MinKey..."
                className="w-full bg-transparent text-sm text-white placeholder-slate-400 focus:outline-none"
              />
              <kbd className="kbd-cap">ESC</kbd>
            </div>

            <div className="max-h-80 overflow-y-auto p-2">
              {filtered.length === 0 ? (
                <div className="py-8 text-center text-xs text-slate-400">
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
                      className={`flex w-full items-center justify-between gap-3 rounded-xl px-3.5 py-2.5 text-left text-xs transition-colors cursor-pointer ${
                        active
                          ? "bg-gradient-to-r from-indigo-500/25 to-cyan-500/15 text-white border border-indigo-400/30"
                          : "text-slate-300 border border-transparent hover:bg-white/5"
                      }`}
                    >
                      <div className="flex items-center gap-3 min-w-0">
                        <Icon
                          className={`h-4 w-4 shrink-0 ${
                            active ? "text-cyan-300" : "text-slate-400"
                          }`}
                        />
                        <span className="truncate font-medium">
                          {item.label}
                        </span>
                      </div>
                      <span className="shrink-0 font-mono text-[11px] text-slate-400">
                        {item.hint}
                      </span>
                    </button>
                  );
                })
              )}
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
