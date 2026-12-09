import { useEffect, useRef, useState } from "react";
import {
  ArrowLeftRight,
  ArrowRightLeft,
  Check,
  ClipboardCopy,
  ClipboardPaste,
  Download,
  FileUp,
  FolderPlus,
  Trash2,
} from "lucide-react";
import { minkeyApi } from "../api";
import {
  Button,
  CheckboxField,
  InlineBanner,
  PageHeader,
  SelectField,
  StatusPill,
  SurfaceCard,
} from "../components/ui/Primitives";
import type { AppSnapshot, Charset, TextCaseTransform } from "../types";

interface ToolkitProfilesPageProps {
  snapshot: AppSnapshot;
  onSnapshotUpdated: (snap: AppSnapshot) => void;
}

const CHARSETS: Array<{ value: Charset; label: string }> = [
  { value: "unicode", label: "Unicode (NFC)" },
  { value: "unicode_composite", label: "Unicode Tổ hợp (NFD)" },
  { value: "vni_windows", label: "VNI Windows" },
  { value: "tcvn3", label: "TCVN3 (ABC)" },
  { value: "cp1258", label: "Windows CP1258" },
];

const CASE_MODES: Array<{ value: TextCaseTransform; label: string }> = [
  { value: "keep", label: "Giữ nguyên kiểu chữ" },
  { value: "upper_case", label: "IN HOA TOÀN BỘ" },
  { value: "lower_case", label: "chữ thường toàn bộ" },
  { value: "title_case", label: "Viết Hoa Đầu Mỗi Từ" },
  { value: "sentence_case", label: "Viết hoa đầu câu" },
];

export function ToolkitProfilesPage({
  snapshot,
  onSnapshotUpdated,
}: ToolkitProfilesPageProps) {
  const [srcCharset, setSrcCharset] = useState<Charset>("unicode");
  const [dstCharset, setDstCharset] = useState<Charset>("unicode");
  const [stripAccents, setStripAccents] = useState(false);
  const [caseMode, setCaseMode] = useState<TextCaseTransform>("keep");
  const [inputText, setInputText] = useState("");
  const [outputText, setOutputText] = useState("");

  const [newProfileName, setNewProfileName] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [toast, setToast] = useState<{ ok: boolean; text: string } | null>(
    null
  );
  const jsonFileInputRef = useRef<HTMLInputElement | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  const notify = (text: string, ok = true) => {
    setToast({ ok, text });
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToast(null);
      toastTimerRef.current = null;
    }, 3400);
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
      notify(`Lỗi chuyển mã: ${String(err)}`, false);
    }
  };

  const handlePasteAndConvert = async () => {
    try {
      const clip = await minkeyApi.readSystemClipboard();
      if (!clip) {
        notify("Clipboard hiện đang trống hoặc không chứa văn bản.", false);
        return;
      }
      setInputText(clip);
      await runConversion(clip);
    } catch (err) {
      notify(`Không thể đọc Clipboard: ${String(err)}`, false);
    }
  };

  const handleCopyResult = async () => {
    if (!outputText) return;
    try {
      await navigator.clipboard.writeText(outputText);
      notify("Đã sao chép văn bản kết quả vào Clipboard!");
    } catch (err) {
      notify(`Không thể sao chép vào Clipboard: ${String(err)}`, false);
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
      notify(`Lỗi tạo hồ sơ: ${String(err)}`, false);
    }
  };

  const handleExportProfileFile = async () => {
    try {
      const json = await minkeyApi.exportBackupJson();
      const blob = new Blob([json], {
        type: "application/json;charset=utf-8",
      });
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
        // Non-fatal
      }
      notify(
        copied
          ? "Đã tải xuống minkey-profiles.minkey.json & sao chép vào Clipboard!"
          : "Đã tải xuống minkey-profiles.minkey.json!"
      );
    } catch (err) {
      notify(`Lỗi xuất hồ sơ: ${String(err)}`, false);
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
      notify(`Lỗi khôi phục: ${String(err)}`, false);
    }
  };

  return (
    <div className="space-y-5">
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

      <PageHeader
        title="Chuyển mã Văn bản & Quản lý Hồ sơ"
        subtitle="Chuyển đổi nhanh giữa Unicode, VNI Windows, TCVN3, biến đổi HOA/thường và sao lưu hồ sơ di động."
      />

      {toast && (
        <InlineBanner tone={toast.ok ? "ok" : "err"}>{toast.text}</InlineBanner>
      )}

      {/* Fast Charset & Case Converter */}
      <SurfaceCard className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <ArrowRightLeft
              className="h-4 w-4"
              style={{ color: "var(--accent-text)" }}
            />
            <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
              Bộ Chuyển Mã & Xử Lý Chuỗi Đa Năng
            </h2>
          </div>

          <div className="flex items-center gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void handlePasteAndConvert()}
            >
              <ClipboardPaste className="h-3.5 w-3.5" />
              <span>Dán & Chuyển ngay</span>
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={!outputText}
              onClick={() => void handleCopyResult()}
            >
              <ClipboardCopy className="h-3.5 w-3.5" />
              <span>Sao chép kết quả</span>
            </Button>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-[1fr_auto_1fr_1fr] items-end gap-2.5">
          <div>
            <div className="mb-1 text-[11.5px] font-medium text-[var(--text-muted)]">
              Bảng mã nguồn
            </div>
            <SelectField
              ariaLabel="Chọn bảng mã nguồn"
              value={srcCharset}
              onChange={setSrcCharset}
              options={CHARSETS}
            />
          </div>

          <Button
            size="sm"
            variant="ghost"
            title="Đảo chiều nguồn / đích"
            className="h-9 w-9 p-0"
            onClick={() => {
              const prevSrc = srcCharset;
              setSrcCharset(dstCharset);
              setDstCharset(prevSrc);
            }}
          >
            <ArrowLeftRight className="h-4 w-4" />
          </Button>

          <div>
            <div className="mb-1 text-[11.5px] font-medium text-[var(--text-muted)]">
              Bảng mã đích
            </div>
            <SelectField
              ariaLabel="Chọn bảng mã đích"
              value={dstCharset}
              onChange={setDstCharset}
              options={CHARSETS}
            />
          </div>

          <div>
            <div className="mb-1 text-[11.5px] font-medium text-[var(--text-muted)]">
              Biến đổi chữ HOA / thường
            </div>
            <SelectField
              ariaLabel="Chọn biến đổi kiểu chữ"
              value={caseMode}
              onChange={setCaseMode}
              options={CASE_MODES}
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2">
          <CheckboxField
            checked={stripAccents}
            onChange={setStripAccents}
            label="Loại bỏ toàn bộ dấu Tiếng Việt (Tiếng Việt → Tieng Viet)"
          />

          <Button
            size="sm"
            variant="primary"
            onClick={() => void runConversion()}
          >
            Thực hiện chuyển đổi
          </Button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          <textarea
            rows={5}
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            placeholder="Nhập hoặc dán văn bản nguồn vào đây..."
            className="control-input w-full rounded-lg p-3 text-[12.5px] leading-relaxed"
          />
          <textarea
            rows={5}
            readOnly
            value={outputText}
            placeholder="Kết quả sau khi chuyển đổi sẽ xuất hiện tại đây..."
            className="control-input w-full rounded-lg p-3 text-[12.5px] leading-relaxed"
            style={{
              borderColor: outputText
                ? "var(--accent-border)"
                : "var(--border-subtle)",
            }}
          />
        </div>
      </SurfaceCard>

      {/* Profile Management & Backup */}
      <SurfaceCard className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
            Hồ sơ cấu hình & Sao lưu di động (.minkey.json)
          </h2>

          <div className="flex items-center gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              onClick={() => void handleExportProfileFile()}
            >
              <Download className="h-3.5 w-3.5" />
              <span>Xuất .minkey.json</span>
            </Button>
            <Button
              size="sm"
              variant="secondary"
              onClick={() => jsonFileInputRef.current?.click()}
            >
              <FileUp className="h-3.5 w-3.5" />
              <span>Nhập .json</span>
            </Button>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <input
            type="text"
            value={newProfileName}
            onChange={(e) => setNewProfileName(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && void handleCreateProfile()}
            placeholder="Tên hồ sơ mới (vd: Gaming, Viết báo cáo...)"
            className="control-input h-9 flex-1 min-w-[220px] rounded-lg px-3 text-[12.5px]"
          />
          <Button
            size="sm"
            variant="primary"
            className="h-9"
            disabled={!newProfileName.trim()}
            onClick={() => void handleCreateProfile()}
          >
            <FolderPlus className="h-3.5 w-3.5" />
            <span>Nhân bản thành hồ sơ mới</span>
          </Button>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
          {snapshot.profiles.map((prof) => {
            const active = prof.id === snapshot.active_profile_id;
            return (
              <div
                key={prof.id}
                className="flex items-center justify-between gap-3 rounded-xl border px-3.5 py-3 transition-colors"
                style={
                  active
                    ? {
                        backgroundColor: "var(--accent-soft)",
                        borderColor: "var(--accent-border)",
                      }
                    : {
                        backgroundColor: "var(--bg-recessed)",
                        borderColor: "var(--border-subtle)",
                      }
                }
              >
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      const snap = await minkeyApi.switchProfile(prof.id);
                      onSnapshotUpdated(snap);
                    } catch (err) {
                      notify(`Lỗi chuyển hồ sơ: ${String(err)}`, false);
                    }
                  }}
                  className="text-left min-w-0 flex-1 cursor-pointer"
                >
                  <div className="flex items-center gap-2">
                    <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                      {prof.name}
                    </span>
                    {active && (
                      <StatusPill tone="accent">
                        <Check className="h-3 w-3" />
                        <span>Đang dùng</span>
                      </StatusPill>
                    )}
                  </div>
                  <div className="mt-0.5 text-[11px] text-[var(--text-muted)]">
                    {active
                      ? "Áp dụng toàn hệ thống"
                      : "Nhấn để chuyển sang hồ sơ này"}
                  </div>
                </button>

                {snapshot.profiles.length > 1 &&
                  (confirmDeleteId === prof.id ? (
                    <div className="flex items-center gap-1 shrink-0">
                      <Button
                        size="sm"
                        variant="danger"
                        onClick={async () => {
                          setConfirmDeleteId(null);
                          try {
                            const snap = await minkeyApi.deleteProfile(prof.id);
                            onSnapshotUpdated(snap);
                            notify(`Đã xoá hồ sơ "${prof.name}".`);
                          } catch (err) {
                            notify(`Lỗi xoá hồ sơ: ${String(err)}`, false);
                          }
                        }}
                      >
                        Xoá ngay
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => setConfirmDeleteId(null)}
                      >
                        Huỷ
                      </Button>
                    </div>
                  ) : (
                    <button
                      type="button"
                      onClick={() => setConfirmDeleteId(prof.id)}
                      title="Xoá hồ sơ"
                      className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-[var(--text-muted)] hover:bg-[var(--status-err-bg)] hover:text-[var(--status-err)] transition-colors cursor-pointer"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  ))}
              </div>
            );
          })}
        </div>
      </SurfaceCard>
    </div>
  );
}
