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
  X,
} from "lucide-react";
import { minkeyApi } from "../api";
import {
  Button,
  CheckboxField,
  InlineBanner,
  PageHeader,
  SettingGroup,
  SurfaceCard,
  Switch,
  SwitchRow,
} from "../components/ui/Primitives";
import type { AppSnapshot, EngineConfig, SnippetEntry } from "../types";

interface SnippetsPageProps {
  engine: EngineConfig;
  snippets: SnippetEntry[];
  onUpdateEngine: (cfg: EngineConfig) => void;
  onUpsertSnippet: (entry: SnippetEntry) => Promise<void>;
  onDeleteSnippet: (trigger: string) => Promise<void>;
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
  const [editingOriginalCaseSensitive, setEditingOriginalCaseSensitive] =
    useState(false);
  const [editingEnabled, setEditingEnabled] = useState(true);
  const [saving, setSaving] = useState(false);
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
  const dragCounterRef = useRef(0);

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

  const resetComposer = () => {
    setTrigger("");
    setExpansion("");
    setCategory("Cá nhân");
    setCaseSensitive(false);
    setEditingOriginalTrigger(null);
    setEditingOriginalCaseSensitive(false);
    setEditingEnabled(true);
  };

  const handleSave = async () => {
    const t = trigger.trim();
    const ex = expansion.trim();
    if (!t || !ex || saving) return;

    setSaving(true);
    try {
      const renamed =
        editingOriginalTrigger !== null &&
        (caseSensitive || editingOriginalCaseSensitive
          ? editingOriginalTrigger !== t
          : editingOriginalTrigger.toLowerCase() !== t.toLowerCase());

      if (renamed && editingOriginalTrigger) {
        await onDeleteSnippet(editingOriginalTrigger);
      }
      await onUpsertSnippet({
        trigger: t,
        expansion: ex,
        category: category.trim() || "Cá nhân",
        enabled: editingOriginalTrigger ? editingEnabled : true,
        case_sensitive: caseSensitive,
      });
      resetComposer();
      flashToast(`Đã lưu gõ tắt "${t}"`);
    } catch (err) {
      flashToast(`Lỗi lưu gõ tắt: ${String(err)}`, false);
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async (targetTrigger: string) => {
    try {
      await onDeleteSnippet(targetTrigger);
      if (editingOriginalTrigger === targetTrigger) {
        resetComposer();
      }
      flashToast(`Đã xoá mẫu gõ tắt "${targetTrigger}"`);
    } catch (err) {
      flashToast(`Lỗi xoá gõ tắt: ${String(err)}`, false);
    }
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
      window.setTimeout(() => URL.revokeObjectURL(url), 1000);

      let copied = false;
      try {
        await navigator.clipboard.writeText(raw);
        copied = true;
      } catch {
        // Non-fatal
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
      onDragEnter={(e) => {
        e.preventDefault();
        dragCounterRef.current += 1;
        setDragOver(true);
      }}
      onDragOver={(e) => {
        e.preventDefault();
      }}
      onDragLeave={(e) => {
        e.preventDefault();
        dragCounterRef.current = Math.max(0, dragCounterRef.current - 1);
        if (dragCounterRef.current === 0) {
          setDragOver(false);
        }
      }}
      onDrop={(e) => {
        e.preventDefault();
        dragCounterRef.current = 0;
        setDragOver(false);
        const file = e.dataTransfer.files?.[0];
        void handleFileSelected(file);
      }}
      className="space-y-5"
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

      <PageHeader
        title="Dynamic Snippets Studio"
        subtitle="Kéo-thả file ukmacro.txt từ UniKey/EVKey, hỗ trợ biến {{clipboard}}, {{date}} và đặt con trỏ {{cursor}}."
        rightSlot={
          <div className="flex flex-wrap items-center gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => fileInputRef.current?.click()}
            >
              <FileUp className="h-3.5 w-3.5" />
              <span>Nhập .txt UniKey</span>
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => setShowUnikeyModal(!showUnikeyModal)}
            >
              <Upload className="h-3.5 w-3.5" />
              <span>Dán bảng mã</span>
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void handleExportUnikeyFile()}
            >
              <Download className="h-3.5 w-3.5" />
              <span>Xuất file</span>
            </Button>
          </div>
        }
      />

      {dragOver && (
        <div
          className="rounded-xl border-2 border-dashed p-5 text-center text-[12.5px] font-semibold"
          style={{
            borderColor: "var(--accent)",
            backgroundColor: "var(--accent-soft)",
            color: "var(--accent-text)",
          }}
        >
          Thả file bảng gõ tắt (.txt) của UniKey hoặc EVKey vào đây để nhập tự
          động
        </div>
      )}

      {statusToast && (
        <InlineBanner tone={statusToast.ok ? "ok" : "err"}>
          {statusToast.text}
        </InlineBanner>
      )}

      {showUnikeyModal && (
        <SurfaceCard className="space-y-3">
          <div className="text-[12.5px] font-semibold text-[var(--text-primary)]">
            Dán nội dung bảng gõ tắt UniKey / EVKey (định dạng từ_tắt:nội_dung)
          </div>
          <textarea
            rows={4}
            value={unikeyText}
            onChange={(e) => setUnikeyText(e.target.value)}
            placeholder={
              ";DO NOT DELETE THIS LINE*** version=1 ***\ntphcm:Thành phố Hồ Chí Minh\nchxh:Cộng hoà Xã hội Chủ nghĩa Việt Nam"
            }
            className="control-input w-full rounded-lg p-3 font-mono text-[12px]"
          />
          <div className="flex justify-end gap-2">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => setShowUnikeyModal(false)}
            >
              Huỷ
            </Button>
            <Button
              size="sm"
              variant="primary"
              onClick={() => void importUnikeyRawContent(unikeyText)}
            >
              Nhập ngay vào MinKey
            </Button>
          </div>
        </SurfaceCard>
      )}

      <SettingGroup>
        <SwitchRow
          checked={engine.snippets_enabled}
          onChange={(next) =>
            onUpdateEngine({ ...engine, snippets_enabled: next })
          }
          label="Kích hoạt Gõ tắt Động"
          description="Tự bung khi nhấn Space, Enter hoặc dấu câu."
        />
        <SwitchRow
          checked={engine.snippets_in_english_mode}
          onChange={(next) =>
            onUpdateEngine({ ...engine, snippets_in_english_mode: next })
          }
          label="Cho phép Gõ tắt cả ở chế độ Tiếng Anh (EN)"
          description="Hữu ích cho mẫu email hoặc code snippet dùng chung."
        />
      </SettingGroup>

      {/* Add / Edit Snippet Composer */}
      <SurfaceCard className="space-y-3.5">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Sparkles
              className="h-4 w-4"
              style={{ color: "var(--accent-text)" }}
            />
            <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
              {editingOriginalTrigger
                ? `Đang chỉnh sửa mẫu "${editingOriginalTrigger}"`
                : "Tạo hoặc cập nhật mẫu gõ tắt"}
            </h2>
          </div>
          {editingOriginalTrigger && (
            <Button size="sm" variant="ghost" onClick={resetComposer}>
              <X className="h-3.5 w-3.5" />
              <span>Huỷ sửa</span>
            </Button>
          )}
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
          <div>
            <label className="block text-[11.5px] font-medium text-[var(--text-muted)] mb-1">
              Từ viết tắt (Trigger)
            </label>
            <input
              type="text"
              value={trigger}
              onChange={(e) => setTrigger(e.target.value)}
              placeholder="Ví dụ: mail, paste, sig"
              className="control-input h-9 w-full rounded-lg px-3 font-mono text-[12.5px]"
            />
          </div>
          <div>
            <label className="block text-[11.5px] font-medium text-[var(--text-muted)] mb-1">
              Nhóm phân loại
            </label>
            <input
              type="text"
              value={category}
              onChange={(e) => setCategory(e.target.value)}
              placeholder="Công việc / Email / Code"
              className="control-input h-9 w-full rounded-lg px-3 text-[12.5px]"
            />
          </div>
          <div className="flex items-end pb-2">
            <CheckboxField
              checked={caseSensitive}
              onChange={setCaseSensitive}
              label="Phân biệt chính xác HOA/thường"
            />
          </div>
        </div>

        <div>
          <label className="block text-[11.5px] font-medium text-[var(--text-muted)] mb-1">
            Nội dung bung ra
          </label>
          <textarea
            rows={2}
            value={expansion}
            onChange={(e) => setExpansion(e.target.value)}
            placeholder="Ví dụ: Kính gửi {{cursor}}, liên kết: {{clipboard}} ({{date}})"
            className="control-input w-full rounded-lg px-3 py-2 text-[12.5px]"
          />

          <div className="mt-2.5 flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-1.5">
              {VARIABLE_TOKENS.map((v) => (
                <button
                  key={v.token}
                  type="button"
                  title={v.desc}
                  onClick={() => setExpansion((prev) => `${prev}${v.token}`)}
                  className="rounded-md border border-[var(--border-default)] bg-[var(--bg-recessed)] px-2 py-1 font-mono text-[11px] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
                >
                  + {v.token}
                </button>
              ))}
            </div>

            <Button
              variant="primary"
              size="sm"
              disabled={saving || !trigger.trim() || !expansion.trim()}
              onClick={() => void handleSave()}
            >
              <Plus className="h-3.5 w-3.5" />
              <span>
                {editingOriginalTrigger ? "Cập nhật Snippet" : "Lưu Snippet"}
              </span>
            </Button>
          </div>
        </div>
      </SurfaceCard>

      {/* Snippet Table */}
      <SurfaceCard className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
            Danh sách mẫu gõ tắt ({filtered.length})
          </h2>
          <div className="relative w-60">
            <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-[var(--text-muted)]" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Tìm từ tắt hoặc nội dung..."
              className="control-input h-8 w-full rounded-lg pl-8 pr-3 text-[12px]"
            />
          </div>
        </div>

        <div className="rounded-xl border border-[var(--border-subtle)] divide-y divide-[var(--border-subtle)] overflow-hidden">
          {filtered.length === 0 ? (
            <div className="py-8 text-center text-[12.5px] text-[var(--text-muted)]">
              Chưa có mẫu gõ tắt phù hợp.
            </div>
          ) : (
            filtered.map((item, idx) => (
              <div
                key={`${item.trigger}-${idx}`}
                className={`perf-list-item flex items-center justify-between gap-3 px-3.5 py-2.5 hover:bg-[var(--bg-surface-hover)] transition-colors ${
                  item.enabled ? "opacity-100" : "opacity-55"
                }`}
              >
                <div className="flex items-center gap-3 min-w-0">
                  <Switch
                    size="sm"
                    checked={item.enabled}
                    ariaLabel={`Bật hoặc tắt gõ tắt ${item.trigger}`}
                    onChange={(next) =>
                      void onUpsertSnippet({ ...item, enabled: next }).catch(
                        (err) => flashToast(String(err), false)
                      )
                    }
                  />
                  <span
                    className="rounded-md border px-2 py-0.5 font-mono text-[12px] font-semibold shrink-0"
                    style={{
                      backgroundColor: "var(--accent-soft)",
                      borderColor: "var(--accent-border)",
                      color: "var(--accent-text)",
                    }}
                  >
                    {item.trigger}
                  </span>
                  <div className="min-w-0">
                    <div className="truncate text-[12.5px] text-[var(--text-primary)]">
                      {item.expansion}
                    </div>
                    <div className="text-[11px] text-[var(--text-muted)]">
                      {item.category || "Mặc định"} ·{" "}
                      {item.case_sensitive
                        ? "Khớp chính xác HOA/thường"
                        : "Tự đồng bộ HOA/thường"}
                    </div>
                  </div>
                </div>

                <div className="flex items-center gap-1 shrink-0">
                  <button
                    type="button"
                    onClick={() => {
                      setTrigger(item.trigger);
                      setExpansion(item.expansion);
                      setCategory(item.category);
                      setCaseSensitive(item.case_sensitive);
                      setEditingOriginalTrigger(item.trigger);
                      setEditingOriginalCaseSensitive(item.case_sensitive);
                      setEditingEnabled(item.enabled);
                    }}
                    title="Chỉnh sửa"
                    className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-muted)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
                  >
                    <Pencil className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleDelete(item.trigger)}
                    title="Xoá"
                    className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-muted)] hover:bg-[var(--status-err-bg)] hover:text-[var(--status-err)] transition-colors cursor-pointer"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </SurfaceCard>
    </div>
  );
}
