import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowRight,
  Download,
  ExternalLink,
  HardDriveDownload,
  Loader2,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import { minkeyApi } from "../../api";
import type { UpdateInfo, UpdateProgressEvent } from "../../types";
import { MinKeyLogo } from "./MinKeyLogo";

interface UpdateModalProps {
  open: boolean;
  update: UpdateInfo | null;
  progress: UpdateProgressEvent | null;
  onResetProgress: () => void;
  onClose: () => void;
  onSkipVersion: (version: string) => void;
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export function UpdateModal({
  open,
  update,
  progress,
  onResetProgress,
  onClose,
  onSkipVersion,
}: UpdateModalProps) {
  const [installing, setInstalling] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!open) {
      setErrorMsg(null);
      setInstalling(false);
    }
  }, [open]);

  useEffect(() => {
    if (progress?.stage === "error") {
      setInstalling(false);
      if (progress.message) {
        setErrorMsg(progress.message);
      }
    }
  }, [progress]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !installing) {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, installing, onClose]);

  const handleInstallNow = async () => {
    if (installing) return;
    onResetProgress();
    setInstalling(true);
    setErrorMsg(null);
    try {
      await minkeyApi.installAvailableUpdate();
    } catch (err) {
      setInstalling(false);
      setErrorMsg(String(err));
    }
  };

  const pct = Math.min(100, Math.max(0, progress?.percent ?? 0));
  const isIndeterminate =
    installing &&
    progress?.stage !== "installing" &&
    progress?.stage !== "verifying" &&
    !progress?.total_bytes;

  return (
    <AnimatePresence>
      {open && update && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
          onClick={() => !installing && onClose()}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 backdrop-blur-md p-4 select-none"
        >
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-labelledby="minkey-update-modal-title"
            initial={{ opacity: 0, scale: 0.96, y: 10 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 8 }}
            transition={{ duration: 0.18, ease: "easeOut" }}
            onClick={(e) => e.stopPropagation()}
            className="relative w-full max-w-lg overflow-hidden rounded-2xl border border-cyan-400/30 glass-shell p-5 shadow-2xl"
          >
            {/* Header */}
            <div className="flex items-start justify-between gap-3">
              <div className="flex items-center gap-3">
                <MinKeyLogo
                  size={44}
                  className="drop-shadow-[0_4px_16px_rgba(6,182,212,0.45)]"
                />
                <div>
                  <div className="flex items-center gap-2">
                    <Sparkles className="h-4 w-4 text-cyan-300" />
                    <h2
                      id="minkey-update-modal-title"
                      className="text-sm font-semibold text-white"
                    >
                      Đã có phiên bản MinKey mới!
                    </h2>
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-2 font-mono text-xs">
                    <span className="rounded-md border border-white/10 bg-white/[0.05] px-2 py-0.5 text-slate-300">
                      v{update.current_version}
                    </span>
                    <ArrowRight className="h-3.5 w-3.5 text-cyan-400" />
                    <span className="rounded-md border border-cyan-400/40 bg-cyan-500/20 px-2 py-0.5 font-semibold text-cyan-200">
                      v{update.latest_version}
                    </span>
                    {update.is_portable && (
                      <span className="rounded-md border border-indigo-400/35 bg-indigo-500/15 px-2 py-0.5 text-[10px] font-semibold text-indigo-200">
                        Portable
                      </span>
                    )}
                  </div>
                </div>
              </div>

              {!installing && (
                <button
                  type="button"
                  onClick={onClose}
                  aria-label="Đóng thông báo cập nhật"
                  className="flex h-7 w-7 items-center justify-center rounded-lg text-slate-400 hover:bg-white/10 hover:text-white cursor-pointer"
                >
                  <X className="h-4 w-4" />
                </button>
              )}
            </div>

            {/* Security Badge */}
            <div className="mt-3.5 flex items-start gap-2 rounded-xl border border-emerald-400/25 bg-emerald-500/10 px-3 py-2 text-[11px] text-emerald-200 leading-relaxed">
              <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-emerald-400" />
              <span>
                Bản phát hành chính chủ từ{" "}
                <strong className="font-semibold">Quốc Minh</strong> · Tự động
                xác thực chữ ký số mật mã Ed25519 trước khi cài đặt.
              </span>
            </div>

            {update.is_portable && (
              <div className="mt-2.5 flex items-start gap-2 rounded-xl border border-indigo-400/25 bg-indigo-500/10 px-3 py-2 text-[11px] text-indigo-200 leading-relaxed">
                <HardDriveDownload className="mt-0.5 h-4 w-4 shrink-0 text-indigo-300" />
                <span>
                  Chế độ <strong>Portable tự cập nhật</strong>: MinKey sẽ tải
                  bản Portable v{update.latest_version} vào cùng thư mục hiện
                  tại, xác thực chữ ký Ed25519, tự thoát, xoá bản cũ và khởi
                  chạy bản mới.
                </span>
              </div>
            )}

            {/* Release Notes */}
            <div className="mt-3.5">
              <div className="mb-1.5 text-[10px] font-semibold uppercase tracking-wider text-slate-400">
                Có gì mới trong phiên bản v{update.latest_version}
              </div>
              <div className="max-h-44 overflow-y-auto whitespace-pre-wrap rounded-xl border border-white/10 bg-black/30 p-3 text-xs text-slate-200 leading-relaxed select-text">
                {update.release_notes}
              </div>
            </div>

            {/* Live Download / Verify / Install Progress Bar */}
            {installing && (
              <div className="mt-4 space-y-2 rounded-xl border border-cyan-400/30 bg-indigo-950/30 p-3.5">
                <div className="flex items-center justify-between gap-2 text-xs">
                  <span className="flex items-center gap-2 font-medium text-cyan-200 min-w-0">
                    <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-cyan-300" />
                    <span className="truncate">
                      {progress?.stage === "installing"
                        ? progress.message ??
                          "Đang cài đặt bản mới và khởi động lại..."
                        : progress?.stage === "verifying"
                          ? progress.message ??
                            "Đang xác thực chữ ký Ed25519..."
                          : progress?.message ?? "Đang tải gói cập nhật..."}
                    </span>
                  </span>
                  <span className="shrink-0 font-mono text-[11px] text-cyan-300">
                    {progress?.total_bytes
                      ? `${formatBytes(progress.downloaded_bytes)} / ${formatBytes(progress.total_bytes)} (${Math.round(pct)}%)`
                      : progress?.downloaded_bytes
                        ? formatBytes(progress.downloaded_bytes)
                        : progress?.stage === "installing"
                          ? "100%"
                          : "Đang tải..."}
                  </span>
                </div>
                <div className="h-2 w-full overflow-hidden rounded-full bg-white/10">
                  {isIndeterminate ? (
                    <div className="h-full rounded-full bg-gradient-to-r from-indigo-500 via-cyan-400 to-emerald-400 progress-indeterminate" />
                  ) : (
                    <div
                      className="h-full rounded-full bg-gradient-to-r from-indigo-500 via-cyan-400 to-emerald-400 transition-all duration-150"
                      style={{
                        width: `${
                          progress?.stage === "installing"
                            ? 100
                            : progress?.stage === "verifying"
                              ? 99
                              : Math.max(4, pct)
                        }%`,
                      }}
                    />
                  )}
                </div>
              </div>
            )}

            {/* Error Notice + Manual Fallback */}
            {errorMsg && (
              <div className="mt-3.5 space-y-2 rounded-xl border border-rose-400/35 bg-rose-500/15 p-3 text-xs text-rose-200 leading-relaxed">
                <div>{errorMsg}</div>
                <button
                  type="button"
                  onClick={() => void minkeyApi.openReleasesPage()}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-white/15 bg-white/10 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-white/20 cursor-pointer"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  <span>Mở trang GitHub Releases để tải thủ công</span>
                </button>
              </div>
            )}

            {/* Footer Action Buttons */}
            <div className="mt-4 flex flex-wrap items-center justify-between gap-2 border-t border-white/10 pt-3.5">
              <button
                type="button"
                disabled={installing}
                onClick={() => onSkipVersion(update.latest_version)}
                className="rounded-lg px-2.5 py-1.5 text-[11px] text-slate-400 hover:bg-white/5 hover:text-slate-200 disabled:opacity-40 cursor-pointer"
              >
                Bỏ qua bản này
              </button>

              <div className="flex items-center gap-2">
                <button
                  type="button"
                  disabled={installing}
                  onClick={onClose}
                  className="rounded-xl border border-white/12 bg-white/[0.04] px-3.5 py-2 text-xs font-medium text-slate-200 hover:bg-white/10 disabled:opacity-40 cursor-pointer"
                >
                  Để sau
                </button>
                <button
                  type="button"
                  disabled={installing}
                  onClick={() => void handleInstallNow()}
                  className="btn-cta-primary flex items-center gap-1.5 rounded-xl bg-gradient-to-r from-indigo-500 to-cyan-500 px-4 py-2 text-xs font-semibold text-white shadow-[0_0_20px_rgba(6,182,212,0.35)] hover:opacity-95 disabled:opacity-50 cursor-pointer"
                >
                  {installing ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <Download className="h-3.5 w-3.5" />
                  )}
                  <span>
                    {installing
                      ? "Đang cập nhật..."
                      : update.is_portable
                        ? "Cập nhật Portable & Mở lại ngay"
                        : "Cập nhật & Khởi động lại ngay"}
                  </span>
                </button>
              </div>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
