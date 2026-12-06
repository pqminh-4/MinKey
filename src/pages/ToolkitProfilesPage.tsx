import { useEffect, useRef, useState } from "react";
import {
  ArrowRightLeft,
  ClipboardCopy,
  ClipboardPaste,
  Download,
  FileUp,
  FolderPlus,
  Leaf,
  Loader2,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-react";
import { minkeyApi } from "../api";
import {
  GlassCard,
  GlassToggle,
  SectionHeader,
} from "../components/ui/GlassPrimitives";
import { MinKeyLogo } from "../components/ui/MinKeyLogo";
import type {
  AppSnapshot,
  Charset,
  TextCaseTransform,
  UpdateInfo,
} from "../types";

interface ToolkitProfilesPageProps {
  snapshot: AppSnapshot;
  onSnapshotUpdated: (snap: AppSnapshot) => void;
  onUpdateFound: (info: UpdateInfo) => void;
  onClearPendingUpdate: () => void;
}

const CHARSETS: Array<{ id: Charset; label: string }> = [
  { id: "unicode", label: "Unicode (NFC)" },
  { id: "unicode_composite", label: "Unicode Tổ hợp (NFD)" },
  { id: "vni_windows", label: "VNI Windows" },
  { id: "tcvn3", label: "TCVN3 (ABC)" },
  { id: "cp1258", label: "Windows CP1258" },
];

const CASE_MODES: Array<{ id: TextCaseTransform; label: string }> = [
  { id: "keep", label: "Giữ nguyên kiểu chữ" },
  { id: "upper_case", label: "IN HOA TOÀN BỘ" },
  { id: "lower_case", label: "chữ thường toàn bộ" },
  { id: "title_case", label: "Viết Hoa Đầu Mỗi Từ" },
  { id: "sentence_case", label: "Viết hoa đầu câu" },
];

export function ToolkitProfilesPage({
  snapshot,
  onSnapshotUpdated,
  onUpdateFound,
  onClearPendingUpdate,
}: ToolkitProfilesPageProps) {
  const [srcCharset, setSrcCharset] = useState<Charset>("unicode");
  const [dstCharset, setDstCharset] = useState<Charset>("unicode");
  const [stripAccents, setStripAccents] = useState(false);
  const [caseMode, setCaseMode] = useState<TextCaseTransform>("keep");
  const [inputText, setInputText] = useState("");
  const [outputText, setOutputText] = useState("");

  const [newProfileName, setNewProfileName] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [syncingAutoStart, setSyncingAutoStart] = useState(false);
  const [updateCheckNote, setUpdateCheckNote] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const jsonFileInputRef = useRef<HTMLInputElement | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    void minkeyApi
      .refreshAutoStartStatus()
      .then((snap) => {
        if (!cancelled) onSnapshotUpdated(snap);
      })
      .catch(() => {
        // Non-fatal: keep existing snapshot
      });
    return () => {
      cancelled = true;
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, [onSnapshotUpdated]);

  const notify = (msg: string) => {
    setToast(msg);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToast(null);
      toastTimerRef.current = null;
    }, 3600);
  };

  const runConversion = async (textOverride?: string) => {
    const src = textOverride ?? inputText;
    try {
      const res = await minkeyApi.convertCharsetText(
        src,
        srcCharset,
        dstCharset,
        stripAccents,
        caseMode
      );
      setOutputText(res);
    } catch (err) {
      notify(`Lỗi chuyển mã: ${String(err)}`);
    }
  };

  const handlePasteAndConvert = async () => {
    try {
      const clip = await minkeyApi.readSystemClipboard();
      if (!clip) {
        notify("Clipboard hiện đang trống hoặc không chứa văn bản.");
        return;
      }
      setInputText(clip);
      await runConversion(clip);
    } catch (err) {
      notify(`Không thể đọc Clipboard: ${String(err)}`);
    }
  };

  const handleCopyResult = async () => {
    if (!outputText) return;
    try {
      await navigator.clipboard.writeText(outputText);
      notify("Đã sao chép văn bản kết quả vào Clipboard!");
    } catch (err) {
      notify(`Không thể sao chép vào Clipboard: ${String(err)}`);
    }
  };

  const handleCreateProfile = async () => {
    if (!newProfileName.trim()) return;
    try {
      const snap = await minkeyApi.createProfile(newProfileName);
      onSnapshotUpdated(snap);
      setNewProfileName("");
      notify("Đã tạo hồ sơ cấu hình mới!");
    } catch (err) {
      notify(`Lỗi tạo hồ sơ: ${String(err)}`);
    }
  };

  const handleExportProfileFile = async () => {
    try {
      const json = await minkeyApi.exportBackupJson();
      const blob = new Blob([json], { type: "application/json;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "minkey-profiles.minkey.json";
      a.click();
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);

      let copied = false;
      try {
        await navigator.clipboard.writeText(json);
        copied = true;
      } catch {
        // Non-fatal: file download already succeeded
      }
      notify(
        copied
          ? "Đã tải xuống minkey-profiles.minkey.json & sao chép vào Clipboard!"
          : "Đã tải xuống minkey-profiles.minkey.json!"
      );
    } catch (err) {
      notify(`Lỗi xuất hồ sơ: ${String(err)}`);
    }
  };

  const handleImportJsonFile = async (file: File | undefined) => {
    if (!file) return;
    try {
      const content = await file.text();
      const snap = await minkeyApi.importBackupJson(content);
      onSnapshotUpdated(snap);
      notify("Đã khôi phục toàn bộ Hồ sơ & Gõ tắt từ file JSON!");
    } catch (err) {
      notify(`Lỗi khôi phục: ${String(err)}`);
    }
  };

  return (
    <div className="space-y-6">
      <input
        ref={jsonFileInputRef}
        type="file"
        accept=".json"
        className="hidden"
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          void handleImportJsonFile(file);
        }}
      />

      <SectionHeader
        title="Công cụ Chuyển mã, Hệ thống & Quản lý Hồ sơ"
        subtitle="Chuyển mã văn bản, cấu hình Khởi động cùng Windows, nâng quyền Administrator và sao lưu hồ sơ di động."
      />

      {toast && (
        <div className="rounded-xl border border-cyan-400/30 bg-cyan-500/15 px-4 py-2.5 text-xs font-medium text-cyan-200 leading-relaxed">
          {toast}
        </div>
      )}

      {/* Windows System Startup, Admin Elevation & Eco RAM */}
      <GlassCard className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Leaf className="h-4 w-4 text-emerald-400" />
            <h3 className="text-sm font-semibold text-white">
              Hệ thống Windows, Quyền Quản trị & Tiết kiệm Bộ nhớ
            </h3>
          </div>

          {snapshot.is_admin ? (
            <span className="flex items-center gap-1.5 rounded-full border border-emerald-400/35 bg-emerald-500/15 px-3 py-1 text-[11px] font-semibold text-emerald-300">
              <ShieldCheck className="h-3.5 w-3.5" />
              <span>Quyền Administrator (Gõ được mọi ứng dụng)</span>
            </span>
          ) : (
            <button
              type="button"
              onClick={async () => {
                try {
                  await minkeyApi.relaunchAsAdmin();
                } catch (err) {
                  notify(String(err));
                }
              }}
              className="flex items-center gap-1.5 rounded-xl border border-amber-400/35 bg-amber-500/15 px-3 py-1.5 text-xs font-semibold text-amber-200 hover:bg-amber-500/25 transition-colors cursor-pointer"
            >
              <ShieldAlert className="h-3.5 w-3.5" />
              <span>Khởi động lại với quyền Administrator</span>
            </button>
          )}
        </div>

        <GlassToggle
          checked={snapshot.auto_start_enabled}
          onChange={async (next) => {
            try {
              const snap = await minkeyApi.setAutoStart(next);
              onSnapshotUpdated(snap);
              if (next) {
                notify(
                  snap.auto_start_elevated
                    ? "Đã bật tự khởi động cùng Windows với quyền Administrator (Task Scheduler COM · không hiện UAC khi bật máy)!"
                    : "Đã bật tự động khởi động MinKey cùng Windows!"
                );
              } else {
                notify("Đã tắt tự động khởi động cùng Windows.");
              }
            } catch (err) {
              notify(String(err));
            }
          }}
          label="Khởi động MinKey tự động cùng Windows"
          description="Tự khởi chạy sẵn sàng ngay khi bạn đăng nhập máy tính (tự dùng Task Scheduler 2.0 COM khi bật quyền Admin trong Program Files)."
          badge={
            !snapshot.auto_start_enabled
              ? "System"
              : snapshot.auto_start_needs_sync
                ? "Chưa đồng bộ OS"
                : snapshot.auto_start_elevated
                  ? snapshot.auto_start_minimized
                    ? "Admin Task · Ẩn Tray"
                    : "Admin Task"
                  : snapshot.auto_start_minimized
                    ? "User Run · Ẩn Tray"
                    : "User Run"
          }
        />

        {snapshot.auto_start_enabled && snapshot.auto_start_needs_sync && (
          <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-400/35 bg-amber-500/12 px-3.5 py-2.5 text-xs text-amber-100">
            <div className="space-y-0.5 leading-relaxed">
              <div className="font-semibold text-amber-200">
                Cấu hình khởi động trên Windows đang lệch so với tuỳ chọn bên dưới
              </div>
              <div className="text-[11px] text-amber-100/85">
                {[
                  snapshot.start_minimized_to_tray &&
                  !snapshot.auto_start_minimized &&
                  !snapshot.auto_start_task_access_denied
                    ? "Thiếu cờ --minimized (cửa sổ sẽ tự bật khi mở máy)"
                    : null,
                  snapshot.auto_start_duplicate_run
                    ? "Tồn tại mục khởi động trùng lặp trong Registry HKCU Run"
                    : null,
                  snapshot.auto_elevate_admin &&
                  snapshot.can_use_elevated_auto_start &&
                  !snapshot.auto_start_elevated
                    ? "Đang dùng Registry User Run cũ thay vì Admin Task Scheduler"
                    : null,
                ]
                  .filter(Boolean)
                  .join(" · ") ||
                  "Nhấn đồng bộ để cập nhật lại cấu hình Windows Task Scheduler / Registry."}
              </div>
            </div>

            <button
              type="button"
              disabled={syncingAutoStart}
              onClick={async () => {
                setSyncingAutoStart(true);
                try {
                  const snap = await minkeyApi.syncAutoStart();
                  onSnapshotUpdated(snap);
                  notify(
                    snap.auto_start_elevated
                      ? "Đã đồng bộ thành công Task Scheduler quyền Admin kèm cờ --minimized & dọn khoá Registry cũ!"
                      : "Đã đồng bộ thành công cấu hình tự khởi động Windows!"
                  );
                } catch (err) {
                  notify(String(err));
                } finally {
                  setSyncingAutoStart(false);
                }
              }}
              className="flex items-center gap-1.5 rounded-xl border border-amber-300/45 bg-amber-400/20 px-3 py-1.5 text-xs font-semibold text-amber-100 hover:bg-amber-400/30 disabled:opacity-50 transition-colors cursor-pointer"
            >
              {syncingAutoStart ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <RefreshCw className="h-3.5 w-3.5" />
              )}
              <span>
                {syncingAutoStart
                  ? "Đang đồng bộ..."
                  : "Đồng bộ cấu hình Windows ngay"}
              </span>
            </button>
          </div>
        )}

        <GlassToggle
          checked={snapshot.start_minimized_to_tray}
          onChange={async (next) => {
            try {
              const snap = await minkeyApi.setStartupPreferences(
                next,
                snapshot.auto_elevate_admin
              );
              onSnapshotUpdated(snap);
              notify(
                next
                  ? "MinKey sẽ chạy ẩn hoàn toàn dưới khay hệ thống khi khởi động cùng Windows."
                  : "MinKey sẽ mở sẵn cửa sổ Dashboard khi khởi động cùng Windows."
              );
            } catch (err) {
              notify(String(err));
            }
          }}
          label="Chạy ẩn dưới khay hệ thống khi tự khởi động"
          description="Không hiện hay nháy cửa sổ Dashboard lúc mở máy — chỉ hiển thị biểu tượng V/E dưới System Tray sẵn sàng gõ ngay."
          badge={
            snapshot.auto_start_enabled &&
            snapshot.start_minimized_to_tray &&
            !snapshot.auto_start_minimized &&
            !snapshot.auto_start_task_access_denied
              ? "Thiếu --minimized"
              : "Tray"
          }
        />

        <GlassToggle
          checked={snapshot.auto_elevate_admin}
          onChange={async (next) => {
            try {
              const snap = await minkeyApi.setStartupPreferences(
                snapshot.start_minimized_to_tray,
                next
              );
              onSnapshotUpdated(snap);
              notify(
                next
                  ? snap.can_use_elevated_auto_start
                    ? "Đã bật tự động quyền Administrator (Task Scheduler không UAC lúc mở máy & tự nâng quyền khi mở thủ công)."
                    : "Đã bật tự nâng quyền khi mở thủ công. Lưu ý: Task Scheduler quyền Admin lúc khởi động chỉ kích hoạt khi cài MinKey vào C:\\Program Files để chống leo thang đặc quyền."
                  : "Đã tắt tự động nâng quyền Administrator."
              );
            } catch (err) {
              notify(String(err));
            }
          }}
          label="Tự động chạy với quyền Administrator"
          description={
            snapshot.can_use_elevated_auto_start
              ? "Gõ tiếng Việt mượt trong mọi cửa sổ quyền Admin (Terminal, Regedit, Game). Khi bật cùng Tự khởi động sẽ đăng ký Task Scheduler không hỏi UAC mỗi lần bật máy."
              : "Đang chạy từ thư mục người dùng (Portable): để đảm bảo bảo mật Windows, Task Scheduler tự khởi động quyền Admin chỉ cho phép khi cài vào C:\\Program Files (bộ cài NSIS/MSI)."
          }
          badge={snapshot.can_use_elevated_auto_start ? "Admin" : "Portable"}
        />

        <GlassToggle
          checked={snapshot.auto_check_updates}
          onChange={async (next) => {
            try {
              const snap = await minkeyApi.setAutoCheckUpdates(next);
              onSnapshotUpdated(snap);
              notify(
                next
                  ? "Đã bật tự động kiểm tra bản cập nhật mới ở tầng nền!"
                  : "Đã tắt tự động kiểm tra cập nhật nền."
              );
            } catch (err) {
              notify(String(err));
            }
          }}
          label="Tự động kiểm tra & thông báo phiên bản mới"
          description={
            snapshot.is_portable
              ? "Kiểm tra từ GitHub Releases và tự tải bản Portable mới vào cùng thư mục sau khi xác thực chữ ký Ed25519."
              : "Kiểm tra định kỳ từ GitHub Releases (kể cả khi đang chạy ẩn dưới khay hệ thống) và xác thực chữ ký số Ed25519 trước khi cập nhật."
          }
          badge="Auto-Update"
        />

        <GlassToggle
          checked={snapshot.eco_ram_mode}
          onChange={async (next) => {
            try {
              const snap = await minkeyApi.setAppPreferences(
                next,
                snapshot.ui_theme
              );
              onSnapshotUpdated(snap);
            } catch (err) {
              notify(String(err));
            }
          }}
          label="Chế độ Eco RAM tối đa (Huỷ hoàn toàn WebView khi đóng cửa sổ)"
          description="Mặc định khi tắt mục này, MinKey dùng Smart WebView2 Suspend (CPU 0%, giảm 60–80% RAM, mở lại từ Tray tức thì <0.1s). Bật Eco RAM nếu muốn giải phóng toàn bộ WebView về ~10MB (mở lại cần ~0.6s khởi tạo ngầm, không nháy màn hình trống)."
          badge={snapshot.eco_ram_mode ? "Eco ~10MB" : "Smart Suspend"}
        />

        <GlassToggle
          checked={snapshot.ui_theme === "light"}
          onChange={async (nextLight) => {
            const nextTheme = nextLight ? "light" : "dark";
            try {
              const snap = await minkeyApi.setAppPreferences(
                snapshot.eco_ram_mode,
                nextTheme
              );
              onSnapshotUpdated(snap);
            } catch (err) {
              notify(String(err));
            }
          }}
          label="Giao diện Sáng (Frosted Pearl Light Glass)"
          description="Chuyển đổi giữa nền kính mờ tối Obsidian Aurora và nền kính mờ sáng hài hoà cùng hiệu ứng Acrylic/Mica của Windows 11."
          badge="Theme"
        />
      </GlassCard>

      {/* Fast Charset & Case Converter */}
      <GlassCard className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <ArrowRightLeft className="h-4 w-4 text-cyan-400" />
            <h3 className="text-sm font-semibold text-white">
              Bộ Chuyển Mã & Xử Lý Chuỗi Đa Năng
            </h3>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void handlePasteAndConvert()}
              className="flex items-center gap-1.5 rounded-lg border border-white/10 bg-white/[0.04] px-2.5 py-1.5 text-xs text-slate-200 hover:bg-white/10 transition-colors cursor-pointer"
            >
              <ClipboardPaste className="h-3.5 w-3.5 text-cyan-400" />
              <span>Dán & Chuyển ngay</span>
            </button>
            <button
              type="button"
              onClick={() => void handleCopyResult()}
              className="flex items-center gap-1.5 rounded-lg border border-white/10 bg-white/[0.04] px-2.5 py-1.5 text-xs text-slate-200 hover:bg-white/10 transition-colors cursor-pointer"
            >
              <ClipboardCopy className="h-3.5 w-3.5 text-indigo-400" />
              <span>Sao chép kết quả</span>
            </button>
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Bảng mã nguồn
            </label>
            <select
              value={srcCharset}
              onChange={(e) => setSrcCharset(e.target.value as Charset)}
              className="w-full rounded-xl border border-white/12 bg-slate-900 px-3 py-2 text-xs text-white focus:outline-none"
            >
              {CHARSETS.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.label}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Bảng mã đích
            </label>
            <select
              value={dstCharset}
              onChange={(e) => setDstCharset(e.target.value as Charset)}
              className="w-full rounded-xl border border-white/12 bg-slate-900 px-3 py-2 text-xs text-white focus:outline-none"
            >
              {CHARSETS.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.label}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Biến đổi chữ HOA / thường
            </label>
            <select
              value={caseMode}
              onChange={(e) =>
                setCaseMode(e.target.value as TextCaseTransform)
              }
              className="w-full rounded-xl border border-white/12 bg-slate-900 px-3 py-2 text-xs text-white focus:outline-none"
            >
              {CASE_MODES.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.label}
                </option>
              ))}
            </select>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2">
          <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
            <input
              type="checkbox"
              checked={stripAccents}
              onChange={(e) => setStripAccents(e.target.checked)}
              className="rounded border-white/20 bg-slate-900 text-cyan-500"
            />
            <span>Loại bỏ toàn bộ dấu Tiếng Việt (Tiếng Việt → Tieng Viet)</span>
          </label>

          <button
            type="button"
            onClick={() => void runConversion()}
            className="btn-cta-primary rounded-xl bg-gradient-to-r from-indigo-500 to-cyan-500 px-4 py-1.5 text-xs font-semibold text-white cursor-pointer"
          >
            Thực hiện Chuyển đổi
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          <textarea
            rows={4}
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            placeholder="Nhập hoặc dán văn bản nguồn vào đây..."
            className="w-full rounded-xl border border-white/12 bg-black/35 p-3 text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
          />
          <textarea
            rows={4}
            readOnly
            value={outputText}
            placeholder="Kết quả sau khi chuyển đổi sẽ xuất hiện tại đây..."
            className="w-full rounded-xl border border-cyan-400/20 bg-black/45 p-3 text-xs text-cyan-100 placeholder-slate-500 focus:outline-none"
          />
        </div>
      </GlassCard>

      {/* Profile Management & Backup */}
      <GlassCard className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-sm font-semibold text-white">
            Hồ sơ Cấu hình & Sao lưu Di động (.minkey.json)
          </h3>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void handleExportProfileFile()}
              className="flex items-center gap-1.5 rounded-xl border border-white/12 bg-white/[0.04] px-3 py-1.5 text-xs text-slate-200 hover:bg-white/10 cursor-pointer"
            >
              <Download className="h-3.5 w-3.5 text-cyan-400" />
              <span>Tải xuống .minkey.json</span>
            </button>
            <button
              type="button"
              onClick={() => jsonFileInputRef.current?.click()}
              className="flex items-center gap-1.5 rounded-xl border border-white/12 bg-white/[0.04] px-3 py-1.5 text-xs text-slate-200 hover:bg-white/10 cursor-pointer"
            >
              <FileUp className="h-3.5 w-3.5 text-indigo-400" />
              <span>Nhập file .json</span>
            </button>
          </div>
        </div>

        <div className="flex items-center gap-2">
          <input
            type="text"
            value={newProfileName}
            onChange={(e) => setNewProfileName(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && void handleCreateProfile()}
            placeholder="Tên hồ sơ mới (vd: Gaming, Viết báo cáo...)"
            className="flex-1 rounded-xl border border-white/12 bg-black/35 px-3 py-2 text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
          />
          <button
            type="button"
            onClick={() => void handleCreateProfile()}
            className="flex items-center gap-1.5 rounded-xl border border-cyan-400/35 bg-cyan-500/15 px-3.5 py-2 text-xs font-semibold text-cyan-200 hover:bg-cyan-500/25 cursor-pointer"
          >
            <FolderPlus className="h-3.5 w-3.5" />
            <span>Nhân bản thành Hồ sơ mới</span>
          </button>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
          {snapshot.profiles.map((prof) => {
            const active = prof.id === snapshot.active_profile_id;
            return (
              <div
                key={prof.id}
                className={`flex items-center justify-between rounded-xl border px-4 py-3 ${
                  active
                    ? "border-cyan-400/45 bg-cyan-500/10"
                    : "border-white/[0.07] bg-white/[0.02]"
                }`}
              >
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const snap = await minkeyApi.switchProfile(prof.id);
                      onSnapshotUpdated(snap);
                    } catch (err) {
                      notify(`Lỗi chuyển hồ sơ: ${String(err)}`);
                    }
                  }}
                  className="text-left cursor-pointer"
                >
                  <div className="text-xs font-semibold text-white">
                    {prof.name}
                  </div>
                  <div className="text-[10px] text-slate-400">
                    {active ? "Đang sử dụng" : "Nhấn để kích hoạt"}
                  </div>
                </button>

                {snapshot.profiles.length > 1 &&
                  (confirmDeleteId === prof.id ? (
                    <div className="flex items-center gap-1.5">
                      <button
                        type="button"
                        onClick={async () => {
                          setConfirmDeleteId(null);
                          try {
                            const snap = await minkeyApi.deleteProfile(prof.id);
                            onSnapshotUpdated(snap);
                            notify(`Đã xoá hồ sơ "${prof.name}".`);
                          } catch (err) {
                            notify(`Lỗi xoá hồ sơ: ${String(err)}`);
                          }
                        }}
                        className="rounded-lg border border-rose-400/45 bg-rose-500/20 px-2 py-1 text-[11px] font-semibold text-rose-200 hover:bg-rose-500/35 cursor-pointer"
                      >
                        Xoá ngay
                      </button>
                      <button
                        type="button"
                        onClick={() => setConfirmDeleteId(null)}
                        className="rounded-lg px-2 py-1 text-[11px] text-slate-400 hover:bg-white/5 hover:text-white cursor-pointer"
                      >
                        Huỷ
                      </button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      onClick={() => setConfirmDeleteId(prof.id)}
                      title="Xoá hồ sơ"
                      className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/15 hover:text-rose-300 cursor-pointer"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  ))}
              </div>
            );
          })}
        </div>
      </GlassCard>

      {/* Author & Software Attribution Card */}
      <GlassCard className="author-card-surface relative overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-4">
          <div className="flex items-center gap-3.5">
            <MinKeyLogo
              size={48}
              className="drop-shadow-[0_4px_18px_rgba(99,102,241,0.42)]"
            />
            <div>
              <div className="flex items-center gap-2">
                <h3 className="text-sm font-semibold text-white">
                  MinKey — Bộ gõ Tiếng Việt Thế hệ Mới
                </h3>
                <span className="rounded-md border border-cyan-400/30 bg-cyan-500/15 px-1.5 py-0.5 font-mono text-[10px] font-semibold text-cyan-200">
                  v{snapshot.app_version}
                </span>
              </div>
              <p className="mt-1 flex items-center gap-1.5 text-xs text-slate-300">
                <Sparkles className="h-3.5 w-3.5 text-cyan-300" />
                <span>Thiết kế & Phát triển bởi</span>
                <strong className="author-gradient-text font-semibold">
                  Quốc Minh
                </strong>
              </p>
            </div>
          </div>

          <div className="flex flex-col items-start sm:items-end gap-2">
            <button
              type="button"
              disabled={checkingUpdate}
              onClick={async () => {
                setCheckingUpdate(true);
                setUpdateCheckNote(null);
                try {
                  const found = await minkeyApi.checkForUpdates(true);
                  if (found) {
                    setUpdateCheckNote(
                      `Đã phát hiện phiên bản mới v${found.latest_version}!`
                    );
                    onUpdateFound(found);
                  } else {
                    onClearPendingUpdate();
                    const msg = `Bạn đang dùng phiên bản mới nhất (v${snapshot.app_version})!`;
                    setUpdateCheckNote(msg);
                    notify(msg);
                  }
                } catch (err) {
                  const msg = String(err);
                  setUpdateCheckNote(msg);
                  notify(msg);
                } finally {
                  setCheckingUpdate(false);
                }
              }}
              className="flex items-center gap-1.5 rounded-xl border border-cyan-400/35 bg-cyan-500/15 px-3.5 py-1.5 text-xs font-semibold text-cyan-200 hover:bg-cyan-500/25 disabled:opacity-50 transition-colors cursor-pointer"
            >
              {checkingUpdate ? (
                <Loader2 className="h-3.5 w-3.5 animate-spin" />
              ) : (
                <RefreshCw className="h-3.5 w-3.5" />
              )}
              <span>
                {checkingUpdate
                  ? "Đang kiểm tra cập nhật..."
                  : "Kiểm tra cập nhật ngay"}
              </span>
            </button>
            {updateCheckNote && (
              <div className="max-w-xs text-left sm:text-right text-[11px] text-cyan-200/90 leading-snug">
                {updateCheckNote}
              </div>
            )}
            <div className="flex flex-wrap items-center gap-1.5">
              {["Rust Core", "Tauri v2", "Spatial Glass HUD", "Ed25519 OTA"].map(
                (badge) => (
                  <span
                    key={badge}
                    className="rounded-full border border-white/10 bg-white/[0.04] px-2.5 py-0.5 font-mono text-[10px] text-slate-300"
                  >
                    {badge}
                  </span>
                )
              )}
            </div>
            <div className="text-[11px] text-slate-500">
              Copyright © 2026 Quốc Minh · All rights reserved.
            </div>
          </div>
        </div>
      </GlassCard>
    </div>
  );
}
