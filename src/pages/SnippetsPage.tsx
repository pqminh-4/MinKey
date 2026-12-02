import { useEffect, useRef, useState } from "react";
import {
  Download,
  FileUp,
  Pencil,
  Plus,
  Search,
  Sparkles,
  Trash2,
  Upload,
} from "lucide-react";
import { minkeyApi } from "../api";
import {
  GlassCard,
  GlassToggle,
  SectionHeader,
} from "../components/ui/GlassPrimitives";
import type { AppSnapshot, EngineConfig, SnippetEntry } from "../types";

interface SnippetsPageProps {
  engine: EngineConfig;
  snippets: SnippetEntry[];
  onUpdateEngine: (cfg: EngineConfig) => void;
  onUpsertSnippet: (entry: SnippetEntry) => void;
  onDeleteSnippet: (trigger: string) => void;
  onSnapshotReplaced: (snap: AppSnapshot) => void;
}

const VARIABLE_TOKENS = [
  { token: "{{date}}", desc: "Ngày hiện tại" },
  { token: "{{date:YYYY-MM-DD}}", desc: "Ngày ISO" },
  { token: "{{time}}", desc: "Giờ:Phút" },
  { token: "{{clipboard}}", desc: "Nội dung Clipboard thực tế" },
  { token: "{{cursor}}", desc: "Đặt con trỏ tại đây" },
];

export function SnippetsPage({
  engine,
  snippets,
  onUpdateEngine,
  onUpsertSnippet,
  onDeleteSnippet,
  onSnapshotReplaced,
}: SnippetsPageProps) {
  const [trigger, setTrigger] = useState("");
  const [expansion, setExpansion] = useState("");
  const [category, setCategory] = useState("Cá nhân");
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [editingOriginalTrigger, setEditingOriginalTrigger] = useState<
    string | null
  >(null);
  const [editingEnabled, setEditingEnabled] = useState(true);
  const [searchQuery, setSearchQuery] = useState("");
  const [showUnikeyModal, setShowUnikeyModal] = useState(false);
  const [unikeyText, setUnikeyText] = useState("");
  const [dragOver, setDragOver] = useState(false);
  const [statusToast, setStatusToast] = useState<{
    ok: boolean;
    text: string;
  } | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  const flashToast = (text: string, ok = true) => {
    setStatusToast({ ok, text });
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setStatusToast(null);
      toastTimerRef.current = null;
    }, 3200);
  };

  const handleSave = () => {
    const t = trigger.trim();
    const ex = expansion.trim();
    if (!t || !ex) return;
    if (
      editingOriginalTrigger &&
      editingOriginalTrigger.toLowerCase() !== t.toLowerCase()
    ) {
      onDeleteSnippet(editingOriginalTrigger);
    }
    onUpsertSnippet({
      trigger: t,
      expansion: ex,
      category: category.trim() || "Cá nhân",
      enabled: editingOriginalTrigger ? editingEnabled : true,
      case_sensitive: caseSensitive,
    });
    setTrigger("");
    setExpansion("");
    setEditingOriginalTrigger(null);
    setEditingEnabled(true);
    flashToast(`Đã lưu gõ tắt "${t}"`);
  };

  const importUnikeyRawContent = async (rawContent: string) => {
    if (!rawContent.trim()) return;
    try {
      const [count, snap] = await minkeyApi.importUnikeyMacros(rawContent);
      onSnapshotReplaced(snap);
      setUnikeyText("");
      setShowUnikeyModal(false);
      flashToast(`Đã nhập thành công ${count} mẫu gõ tắt từ UniKey/EVKey!`);
    } catch (err) {
      flashToast(`Lỗi nhập bảng gõ tắt: ${String(err)}`, false);
    }
  };

  const handleFileSelected = async (file: File | undefined) => {
    if (!file) return;
    try {
      const content = await file.text();
      await importUnikeyRawContent(content);
    } catch (err) {
      flashToast(`Không thể đọc file: ${String(err)}`, false);
    }
  };

  const handleExportUnikeyFile = async () => {
    try {
      const raw = await minkeyApi.exportUnikeyMacros();
      const blob = new Blob([raw], { type: "text/plain;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = "minkey-unikey-macros.txt";
      a.click();
      URL.revokeObjectURL(url);

      let copied = false;
      try {
        await navigator.clipboard.writeText(raw);
        copied = true;
      } catch {
        // Non-fatal: file download already succeeded
      }
      flashToast(
        copied
          ? "Đã tải xuống minkey-unikey-macros.txt & sao chép vào Clipboard!"
          : "Đã tải xuống minkey-unikey-macros.txt!"
      );
    } catch (err) {
      flashToast(`Lỗi xuất file UniKey: ${String(err)}`, false);
    }
  };

  const filtered = snippets.filter((s) => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return true;
    return (
      s.trigger.toLowerCase().includes(q) ||
      s.expansion.toLowerCase().includes(q) ||
      s.category.toLowerCase().includes(q)
    );
  });

  return (
    <div
      onDragOver={(e) => {
        e.preventDefault();
        setDragOver(true);
      }}
      onDragLeave={() => setDragOver(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragOver(false);
        const file = e.dataTransfer.files?.[0];
        void handleFileSelected(file);
      }}
      className="space-y-6"
    >
      <input
        ref={fileInputRef}
        type="file"
        accept=".txt"
        className="hidden"
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          void handleFileSelected(file);
        }}
      />

      <SectionHeader
        title="Dynamic Snippets Studio (Gõ tắt Thế hệ mới)"
        subtitle="Hỗ trợ kéo-thả file ukmacro.txt từ UniKey/EVKey, chèn biến động {{clipboard}}, {{date}} và đặt con trỏ {{cursor}}."
        rightSlot={
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => fileInputRef.current?.click()}
              className="flex items-center gap-1.5 rounded-xl border border-cyan-400/35 bg-cyan-500/15 px-3 py-1.5 text-xs font-medium text-cyan-200 hover:bg-cyan-500/25 transition-colors cursor-pointer"
            >
              <FileUp className="h-3.5 w-3.5" />
              <span>Chọn file .txt UniKey</span>
            </button>
            <button
              type="button"
              onClick={() => setShowUnikeyModal(!showUnikeyModal)}
              className="flex items-center gap-1.5 rounded-xl border border-white/12 bg-white/[0.04] px-3 py-1.5 text-xs text-slate-200 hover:bg-white/10 transition-colors cursor-pointer"
            >
              <Upload className="h-3.5 w-3.5 text-indigo-400" />
              <span>Dán bảng mã</span>
            </button>
            <button
              type="button"
              onClick={() => void handleExportUnikeyFile()}
              className="flex items-center gap-1.5 rounded-xl border border-white/12 bg-white/[0.04] px-3 py-1.5 text-xs text-slate-200 hover:bg-white/10 transition-colors cursor-pointer"
            >
              <Download className="h-3.5 w-3.5 text-emerald-400" />
              <span>Xuất file UniKey</span>
            </button>
          </div>
        }
      />

      {dragOver && (
        <div className="rounded-2xl border-2 border-dashed border-cyan-400 bg-cyan-500/15 p-6 text-center text-xs font-semibold text-cyan-200">
          Thả file bảng gõ tắt (.txt) của UniKey hoặc EVKey vào đây để nhập tự
          động!
        </div>
      )}

      {statusToast && (
        <div
          className={`rounded-xl border px-4 py-2.5 text-xs font-medium ${
            statusToast.ok
              ? "border-emerald-400/30 bg-emerald-500/15 text-emerald-200"
              : "border-rose-400/35 bg-rose-500/15 text-rose-200"
          }`}
        >
          {statusToast.text}
        </div>
      )}

      {showUnikeyModal && (
        <GlassCard className="space-y-3 border-cyan-400/30">
          <div className="text-xs font-semibold text-cyan-200">
            Dán nội dung file bảng gõ tắt UniKey / EVKey (định dạng
            từ_tắt:nội_dung)
          </div>
          <textarea
            rows={4}
            value={unikeyText}
            onChange={(e) => setUnikeyText(e.target.value)}
            placeholder={
              ";DO NOT DELETE THIS LINE*** version=1 ***\ntphcm:Thành phố Hồ Chí Minh\nchxh:Cộng hoà Xã hội Chủ nghĩa Việt Nam"
            }
            className="w-full rounded-xl border border-white/12 bg-black/40 p-3 font-mono text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
          />
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => setShowUnikeyModal(false)}
              className="rounded-lg px-3 py-1.5 text-xs text-slate-400 hover:text-white cursor-pointer"
            >
              Huỷ
            </button>
            <button
              type="button"
              onClick={() => void importUnikeyRawContent(unikeyText)}
              className="rounded-lg bg-gradient-to-r from-indigo-500 to-cyan-500 px-4 py-1.5 text-xs font-semibold text-white cursor-pointer"
            >
              Nhập ngay vào MinKey
            </button>
          </div>
        </GlassCard>
      )}

      <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
        <GlassToggle
          checked={engine.snippets_enabled}
          onChange={(next) =>
            onUpdateEngine({ ...engine, snippets_enabled: next })
          }
          label="Kích hoạt Gõ tắt Động"
          description="Tự bung khi nhấn Space, Enter hoặc dấu câu."
        />
        <GlassToggle
          checked={engine.snippets_in_english_mode}
          onChange={(next) =>
            onUpdateEngine({ ...engine, snippets_in_english_mode: next })
          }
          label="Cho phép Gõ tắt cả ở chế độ Tiếng Anh (EN)"
          description="Hữu ích cho mẫu email hoặc code snippet dùng chung."
        />
      </div>

      {/* Add / Edit Snippet Composer */}
      <GlassCard className="space-y-4">
        <div className="flex items-center gap-2">
          <Sparkles className="h-4 w-4 text-cyan-400" />
          <h3 className="text-sm font-semibold text-white">
            Tạo hoặc Cập nhật Mẫu Gõ tắt
          </h3>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Từ viết tắt (Trigger)
            </label>
            <input
              type="text"
              value={trigger}
              onChange={(e) => setTrigger(e.target.value)}
              placeholder="Ví dụ: mail, paste, sig"
              className="w-full rounded-xl border border-white/12 bg-black/35 px-3 py-2 font-mono text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
            />
          </div>
          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Nhóm phân loại
            </label>
            <input
              type="text"
              value={category}
              onChange={(e) => setCategory(e.target.value)}
              placeholder="Công việc / Email / Code"
              className="w-full rounded-xl border border-white/12 bg-black/35 px-3 py-2 text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
            />
          </div>
          <div className="flex items-end">
            <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer pb-2">
              <input
                type="checkbox"
                checked={caseSensitive}
                onChange={(e) => setCaseSensitive(e.target.checked)}
                className="rounded border-white/20 bg-slate-900 text-cyan-500"
              />
              <span>Phân biệt chính xác HOA/thường</span>
            </label>
          </div>
        </div>

        <div>
          <label className="block text-[11px] text-slate-400 mb-1">
            Nội dung bung ra (Chèn nhanh biến động bên dưới)
          </label>
          <textarea
            rows={2}
            value={expansion}
            onChange={(e) => setExpansion(e.target.value)}
            placeholder="Ví dụ: Kính gửi {{cursor}}, liên kết: {{clipboard}} ({{date}})"
            className="w-full rounded-xl border border-white/12 bg-black/35 px-3.5 py-2.5 text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
          />

          <div className="mt-2 flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              {VARIABLE_TOKENS.map((v) => (
                <button
                  key={v.token}
                  type="button"
                  title={v.desc}
                  onClick={() => setExpansion((prev) => `${prev}${v.token}`)}
                  className="rounded-lg border border-indigo-400/25 bg-indigo-500/10 px-2 py-1 font-mono text-[11px] text-indigo-200 hover:bg-indigo-500/25 transition-colors cursor-pointer"
                >
                  + {v.token}
                </button>
              ))}
            </div>

            <button
              type="button"
              onClick={handleSave}
              className="flex items-center gap-1.5 rounded-xl bg-gradient-to-r from-indigo-500 to-cyan-500 px-4 py-2 text-xs font-semibold text-white shadow-[0_0_16px_rgba(6,182,212,0.3)] hover:opacity-95 transition-opacity cursor-pointer"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>Lưu Snippet</span>
            </button>
          </div>
        </div>
      </GlassCard>

      {/* Snippet Table */}
      <GlassCard className="space-y-3">
        <div className="flex items-center justify-between gap-3">
          <h3 className="text-sm font-semibold text-white">
            Danh sách Mẫu Gõ tắt ({filtered.length})
          </h3>
          <div className="relative w-60">
            <Search className="absolute left-3 top-2 h-3.5 w-3.5 text-slate-400" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Tìm từ tắt hoặc nội dung..."
              className="w-full rounded-lg border border-white/10 bg-black/30 pl-8 pr-3 py-1.5 text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
            />
          </div>
        </div>

        <div className="space-y-2">
          {filtered.map((item, idx) => (
            <div
              key={`${item.trigger}-${idx}`}
              className={`flex items-center justify-between gap-4 rounded-xl border border-white/[0.06] bg-white/[0.02] px-4 py-2.5 transition-opacity ${
                item.enabled ? "opacity-100" : "opacity-55"
              }`}
            >
              <div className="flex items-center gap-3 min-w-0">
                <button
                  type="button"
                  onClick={() =>
                    onUpsertSnippet({ ...item, enabled: !item.enabled })
                  }
                  title={item.enabled ? "Tạm tắt mẫu này" : "Bật lại mẫu này"}
                  aria-label={`Bật hoặc tắt gõ tắt ${item.trigger}`}
                  className={`relative inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer ${
                    item.enabled
                      ? "bg-gradient-to-r from-indigo-500 to-cyan-500 border-cyan-300/40"
                      : "bg-slate-800/90 border-white/10"
                  }`}
                >
                  <span
                    className={`inline-block h-3.5 w-3.5 transform rounded-full bg-white transition-transform ${
                      item.enabled ? "translate-x-4" : "translate-x-0.5"
                    }`}
                  />
                </button>
                <span className="rounded-lg border border-cyan-400/30 bg-cyan-500/10 px-2.5 py-1 font-mono text-xs font-bold text-cyan-300 shrink-0">
                  {item.trigger}
                </span>
                <div className="min-w-0">
                  <div className="truncate text-xs text-slate-100">
                    {item.expansion}
                  </div>
                  <div className="text-[10px] text-slate-500">
                    {item.category || "Mặc định"} ·{" "}
                    {item.case_sensitive
                      ? "Khớp chính xác HOA/thường"
                      : "Tự đồng bộ HOA/thường"}
                  </div>
                </div>
              </div>

              <div className="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  onClick={() => {
                    setTrigger(item.trigger);
                    setExpansion(item.expansion);
                    setCategory(item.category);
                    setCaseSensitive(item.case_sensitive);
                    setEditingOriginalTrigger(item.trigger);
                    setEditingEnabled(item.enabled);
                  }}
                  title="Chỉnh sửa"
                  className="rounded-lg p-1.5 text-slate-400 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
                >
                  <Pencil className="h-3.5 w-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => onDeleteSnippet(item.trigger)}
                  title="Xoá"
                  className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/15 hover:text-rose-300 transition-colors cursor-pointer"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>
          ))}
        </div>
      </GlassCard>
    </div>
  );
}
