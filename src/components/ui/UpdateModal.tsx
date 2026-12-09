import { useEffect, useState } from "react";
import {
  ArrowRight,
  Download,
  ExternalLink,
  HardDriveDownload,
  Loader2,
  ShieldCheck,
  X,
} from "lucide-react";
import { minkeyApi } from "../../api";
import type { UpdateInfo, UpdateProgressEvent } from "../../types";
import { MinKeyLogo } from "./MinKeyLogo";
import { Button, InlineBanner, StatusPill } from "./Primitives";

interface UpdateModalProps {
  open: boolean;
  lite?: boolean;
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
  lite = false,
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

  if (!open || !update) return null;

  return (
    <div
      onClick={() => !installing && onClose()}
      className="modal-scrim mk-fade-in fixed inset-0 z-50 flex items-center justify-center p-4 select-none"
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="minkey-update-modal-title"
        onClick={(e) => e.stopPropagation()}
        className="surface-overlay mk-modal-in relative w-full max-w-lg overflow-hidden rounded-xl p-5"
      >
        {/* Header */}
        <div className="flex items-start justify-between gap-3">
          <div className="flex items-center gap-3">
            <MinKeyLogo size={40} lite={lite} />
            <div>
              <h2
                id="minkey-update-modal-title"
                className="text-[15px] font-semibold text-[var(--text-primary)]"
              >
                Đã có phiên bản MinKey mới
              </h2>
              <div className="mt-1 flex flex-wrap items-center gap-1.5 font-mono text-[11.5px]">
                <StatusPill tone="neutral">v{update.current_version}</StatusPill>
                <ArrowRight className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                <StatusPill tone="accent">v{update.latest_version}</StatusPill>
                {update.is_portable && (
                  <StatusPill tone="neutral">Portable</StatusPill>
                )}
              </div>
            </div>
          </div>

          {!installing && (
            <button
              type="button"
              onClick={onClose}
              aria-label="Đóng thông báo cập nhật"
              className="flex h-7 w-7 items-center justify-center rounded-lg text-[var(--text-muted)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          )}
        </div>

        {/* Security & Portable Info */}
        <div className="mt-4 space-y-2">
          <InlineBanner tone="ok">
            <div className="flex items-start gap-2 text-[12px]">
              <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0" />
              <span>
                Bản phát hành chính chủ từ <strong>Quốc Minh</strong> · Tự động
                xác thực chữ ký mật mã Ed25519 trước khi cài đặt.
              </span>
            </div>
          </InlineBanner>

          {update.is_portable && (
            <InlineBanner tone="accent">
              <div className="flex items-start gap-2 text-[12px]">
                <HardDriveDownload
                  className="mt-0.5 h-4 w-4 shrink-0"
                  style={{ color: "var(--accent-text)" }}
                />
                <span>
                  Chế độ <strong>Portable tự cập nhật</strong>: MinKey tải bản v
                  {update.latest_version} vào cùng thư mục hiện tại, xác thực
                  Ed25519 và tự khởi động lại.
                </span>
              </div>
            </InlineBanner>
          )}
        </div>

        {/* Release Notes */}
        <div className="mt-4">
          <div className="mb-1.5 text-[11px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
            Ghi chú phát hành v{update.latest_version}
          </div>
          <div className="max-h-44 overflow-y-auto whitespace-pre-wrap rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-recessed)] p-3 text-[12.5px] text-[var(--text-secondary)] leading-relaxed select-text">
            {update.release_notes}
          </div>
        </div>

        {/* Progress */}
        {installing && (
          <div className="mt-4 space-y-2 rounded-lg border border-[var(--border-default)] bg-[var(--bg-recessed)] p-3">
            <div className="flex items-center justify-between gap-2 text-[12px]">
              <span className="flex items-center gap-2 font-medium text-[var(--text-primary)] min-w-0">
                <Loader2
                  className="h-3.5 w-3.5 shrink-0 mk-spinner"
                  style={{ color: "var(--accent-text)" }}
                />
                <span className="truncate">
                  {progress?.stage === "installing"
                    ? progress.message ??
                      "Đang cài đặt bản mới và khởi động lại..."
                    : progress?.stage === "verifying"
                      ? progress.message ?? "Đang xác thực chữ ký Ed25519..."
                      : progress?.message ?? "Đang tải gói cập nhật..."}
                </span>
              </span>
              <span className="shrink-0 font-mono text-[11px] tabular-nums text-[var(--text-secondary)]">
                {progress?.total_bytes
                  ? `${formatBytes(progress.downloaded_bytes)} / ${formatBytes(progress.total_bytes)} (${Math.round(pct)}%)`
                  : progress?.downloaded_bytes
                    ? formatBytes(progress.downloaded_bytes)
                    : progress?.stage === "installing"
                      ? "100%"
                      : "Đang tải..."}
              </span>
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-elevated)]">
              {isIndeterminate ? (
                <div
                  className="h-full rounded-full mk-progress-indeterminate"
                  style={{ backgroundColor: "var(--accent)" }}
                />
              ) : (
                <div
                  className="h-full rounded-full transition-[width] duration-150"
                  style={{
                    backgroundColor: "var(--accent)",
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

        {errorMsg && (
          <div className="mt-3.5">
            <InlineBanner
              tone="err"
              rightSlot={
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={() => void minkeyApi.openReleasesPage()}
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  <span>Tải thủ công</span>
                </Button>
              }
            >
              {errorMsg}
            </InlineBanner>
          </div>
        )}

        {/* Footer */}
        <div className="mt-5 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3.5">
          <Button
            variant="ghost"
            size="sm"
            disabled={installing}
            onClick={() => onSkipVersion(update.latest_version)}
          >
            Bỏ qua bản này
          </Button>

          <div className="flex items-center gap-2">
            <Button
              variant="secondary"
              size="sm"
              disabled={installing}
              onClick={onClose}
            >
              Để sau
            </Button>
            <Button
              variant="primary"
              size="sm"
              disabled={installing}
              onClick={() => void handleInstallNow()}
            >
              {installing ? (
                <Loader2 className="h-3.5 w-3.5 mk-spinner" />
              ) : (
                <Download className="h-3.5 w-3.5" />
              )}
              <span>
                {installing
                  ? "Đang cập nhật..."
                  : update.is_portable
                    ? "Cập nhật Portable ngay"
                    : "Cập nhật & Mở lại ngay"}
              </span>
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
