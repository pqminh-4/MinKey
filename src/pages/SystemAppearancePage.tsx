import { useEffect, useRef, useState } from "react";
import {
  Check,
  Cpu,
  Feather,
  Gauge,
  Loader2,
  Monitor,
  Palette,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { minkeyApi } from "../api";
import { MinKeyLogo } from "../components/ui/MinKeyLogo";
import {
  Button,
  InlineBanner,
  PageHeader,
  SettingGroup,
  StatusPill,
  SurfaceCard,
  SwitchRow,
} from "../components/ui/Primitives";
import type {
  AppSnapshot,
  PerformanceMode,
  UiAccent,
  UpdateInfo,
} from "../types";

interface SystemAppearancePageProps {
  snapshot: AppSnapshot;
  onUpdatePreferences: (patch: {
    eco_ram_mode?: boolean;
    ui_theme?: string;
    ui_accent?: UiAccent | string;
    performance_mode?: PerformanceMode | string;
  }) => Promise<void>;
  onSnapshotUpdated: (snap: AppSnapshot) => void;
  onUpdateFound: (info: UpdateInfo) => void;
  onClearPendingUpdate: () => void;
}

const PERF_CARDS: Array<{
  id: PerformanceMode;
  title: string;
  subtitle: string;
  bullets: string[];
  icon: typeof Gauge;
}> = [
  {
    id: "auto",
    title: "Tự động theo máy",
    subtitle: "Khuyên dùng · Tự điều chỉnh thông minh",
    bullets: [
      "Tự chọn Siêu nhẹ nếu RAM ≤ 8 GB, CPU ≤ 4 luồng hoặc Win 10",
      "Tôn trọng cài đặt tắt trong suốt / animation của Windows",
    ],
    icon: Gauge,
  },
  {
    id: "quality",
    title: "Đẹp đầy đủ",
    subtitle: "Chất lượng hình ảnh tối đa",
    bullets: [
      "Nền kính Windows 11 Mica mượt mà & bóng đổ tinh tế",
      "Chuyển cảnh 140ms & Floating HUD 4x SSAA 60fps",
    ],
    icon: Sparkles,
  },
  {
    id: "lite",
    title: "Siêu nhẹ (Máy yếu)",
    subtitle: "Ưu tiên tốc độ phản hồi & tiết kiệm GPU/RAM",
    bullets: [
      "Tắt 100% DWM blur, shadow & animation (kéo cửa sổ mượt 60fps)",
      "Floating HUD 1-frame, giảm RAM WebView2 & ngắt IPC thừa",
    ],
    icon: Feather,
  },
];

const ACCENT_SWATCHES: Array<{
  id: UiAccent;
  label: string;
  swatch: string;
}> = [
  { id: "sapphire", label: "Sapphire", swatch: "#3b82f6" },
  { id: "indigo", label: "Indigo", swatch: "#6366f1" },
  { id: "emerald", label: "Emerald", swatch: "#10b981" },
  { id: "amber", label: "Amber", swatch: "#d97706" },
  { id: "rose", label: "Rose", swatch: "#e11d48" },
];

export function SystemAppearancePage({
  snapshot,
  onUpdatePreferences,
  onSnapshotUpdated,
  onUpdateFound,
  onClearPendingUpdate,
}: SystemAppearancePageProps) {
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [syncingAutoStart, setSyncingAutoStart] = useState(false);
  const [updateCheckNote, setUpdateCheckNote] = useState<string | null>(null);
  const [toast, setToast] = useState<{ ok: boolean; text: string } | null>(
    null
  );
  const toastTimerRef = useRef<number | null>(null);

  useEffect(() => {
    let cancelled = false;
    void minkeyApi
      .refreshAutoStartStatus()
      .then((snap) => {
        if (!cancelled) onSnapshotUpdated(snap);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, [onSnapshotUpdated]);

  const notify = (text: string, ok = true) => {
    setToast({ ok, text });
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToast(null);
      toastTimerRef.current = null;
    }, 3600);
  };

  const isLite = snapshot.effective_performance_mode === "lite";
  const hw = snapshot.hardware_profile;
  const ramGb =
    hw.total_ram_mb > 0
      ? `${Math.max(1, Math.round(hw.total_ram_mb / 1024))} GB RAM`
      : "RAM —";

  return (
    <div className="space-y-5">
      <PageHeader
        title="Giao diện, Hiệu năng & Hệ thống"
        subtitle="Tuỳ chỉnh chế độ cho máy cấu hình yếu, phong cách Sáng/Tối, màu nhấn và thiết lập Windows."
      />

      {toast && (
        <InlineBanner tone={toast.ok ? "ok" : "err"}>{toast.text}</InlineBanner>
      )}

      {/* 1. Performance & Low-Spec Studio */}
      <SurfaceCard className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <Feather
              className="h-4 w-4"
              style={{ color: isLite ? "var(--status-ok)" : "var(--accent-text)" }}
            />
            <div>
              <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
                Chế độ Hiệu năng & Tối ưu Máy cấu hình yếu
              </h2>
              <p className="text-[11.5px] text-[var(--text-muted)]">
                Chuyển đổi tức thì cả DWM Windows, hiệu ứng giao diện và Floating
                HUD mà không cần khởi động lại.
              </p>
            </div>
          </div>

          <StatusPill tone={isLite ? "ok" : "accent"}>
            {isLite ? "Đang chạy: Siêu nhẹ" : "Đang chạy: Đẹp đầy đủ"}
          </StatusPill>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
          {PERF_CARDS.map((card) => {
            const Icon = card.icon;
            const active = snapshot.performance_mode === card.id;
            return (
              <button
                key={card.id}
                type="button"
                onClick={() =>
                  void onUpdatePreferences({ performance_mode: card.id })
                }
                className="flex flex-col justify-between rounded-xl border p-3.5 text-left transition-colors cursor-pointer"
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
                <div>
                  <div className="flex items-center justify-between gap-2">
                    <span className="flex items-center gap-2 text-[13px] font-semibold text-[var(--text-primary)]">
                      <Icon
                        className="h-4 w-4 shrink-0"
                        style={{
                          color: active
                            ? "var(--accent-text)"
                            : "var(--text-muted)",
                        }}
                      />
                      <span>{card.title}</span>
                    </span>
                    {active && (
                      <Check
                        className="h-4 w-4 shrink-0"
                        style={{ color: "var(--accent-text)" }}
                      />
                    )}
                  </div>
                  <div className="mt-1 text-[11px] font-medium text-[var(--text-muted)]">
                    {card.subtitle}
                  </div>
                  <ul className="mt-2.5 space-y-1 text-[11.5px] text-[var(--text-secondary)] leading-snug">
                    {card.bullets.map((b) => (
                      <li key={b} className="flex items-start gap-1.5">
                        <span
                          className="mt-1.5 h-1 w-1 rounded-full shrink-0"
                          style={{ backgroundColor: "var(--text-muted)" }}
                        />
                        <span>{b}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              </button>
            );
          })}
        </div>

        {/* Live Hardware & Optimization Diagnostics */}
        <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-recessed)] p-3.5 space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[12px]">
            <div className="flex flex-wrap items-center gap-2 text-[var(--text-secondary)]">
              <Cpu className="h-3.5 w-3.5 text-[var(--text-muted)]" />
              <span className="font-medium text-[var(--text-primary)]">
                Cấu hình phát hiện:
              </span>
              <span className="text-[12px] tabular-nums">
                {hw.is_windows_11 ? "Windows 11" : "Windows 10"} · {ramGb} ·{" "}
                {hw.logical_cpus} luồng
              </span>
              {hw.is_remote_desktop && (
                <StatusPill tone="warn">RDP Session</StatusPill>
              )}
            </div>
            <span className="text-[11px] text-[var(--text-muted)]">
              {hw.recommendation_reason}
            </span>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 pt-1 border-t border-[var(--border-subtle)] text-[11px]">
            {[
              {
                label: "Nền cửa sổ DWM",
                val: isLite
                  ? "Solid Opaque (0% blur)"
                  : hw.supports_mica
                    ? "Windows 11 Mica"
                    : "Acrylic nhẹ",
              },
              {
                label: "Hiệu ứng CSS",
                val: isLite ? "Tắt (Phản hồi 0ms)" : "Chuyển cảnh 140ms",
              },
              {
                label: "Floating HUD",
                val: isLite ? "1-frame (Không timer)" : "4x SSAA · 60fps",
              },
              {
                label: "WebView2 & IPC",
                val: isLite ? "Low-RAM · Chỉ soi khi gõ" : "Mặc định trực tiếp",
              },
            ].map((item) => (
              <div
                key={item.label}
                className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-2"
              >
                <div className="text-[10px] uppercase tracking-wider text-[var(--text-muted)]">
                  {item.label}
                </div>
                <div className="mt-0.5 font-medium text-[var(--text-primary)] truncate">
                  {item.val}
                </div>
              </div>
            ))}
          </div>
        </div>
      </SurfaceCard>

      {/* 2. Appearance & Accent Personalization */}
      <SurfaceCard className="space-y-4">
        <div className="flex items-center gap-2">
          <Palette
            className="h-4 w-4"
            style={{ color: "var(--accent-text)" }}
          />
          <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
            Giao diện & Bảng màu nhấn (Accent)
          </h2>
        </div>

        {/* Dark / Light Mini-Preview Cards */}
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          {[
            {
              id: "dark",
              title: "Tối — Obsidian Graphite",
              desc: "Dịu mắt ban đêm, nền than trung tính sắc nét.",
              bg: "#0e1117",
              rail: "#131720",
              card: "#171c26",
              bar: "#263042",
            },
            {
              id: "light",
              title: "Sáng — Porcelain Studio",
              desc: "Sạch sẽ ban ngày, tương phản cao chuẩn Fluent.",
              bg: "#f4f6f9",
              rail: "#eceff4",
              card: "#ffffff",
              bar: "#cbd5e1",
            },
          ].map((t) => {
            const active = snapshot.ui_theme === t.id;
            return (
              <button
                key={t.id}
                type="button"
                onClick={() => void onUpdatePreferences({ ui_theme: t.id })}
                className="flex items-center gap-3.5 rounded-xl border p-3 text-left transition-colors cursor-pointer"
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
                {/* Pure-CSS Mini Window Thumbnail */}
                <div
                  className="flex h-12 w-18 shrink-0 overflow-hidden rounded-lg border border-black/15"
                  style={{ backgroundColor: t.bg }}
                >
                  <div
                    className="w-5 h-full p-1 space-y-1"
                    style={{ backgroundColor: t.rail }}
                  >
                    <div
                      className="h-1.5 w-full rounded-sm"
                      style={{ backgroundColor: "var(--accent)" }}
                    />
                    <div
                      className="h-1 w-2/3 rounded-sm"
                      style={{ backgroundColor: t.bar }}
                    />
                    <div
                      className="h-1 w-3/4 rounded-sm"
                      style={{ backgroundColor: t.bar }}
                    />
                  </div>
                  <div className="flex-1 p-1.5 space-y-1">
                    <div
                      className="h-3.5 w-full rounded-sm"
                      style={{ backgroundColor: t.card }}
                    />
                    <div
                      className="h-4 w-full rounded-sm"
                      style={{ backgroundColor: t.card }}
                    />
                  </div>
                </div>

                <div className="min-w-0 flex-1">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                      {t.title}
                    </span>
                    {active && (
                      <Check
                        className="h-4 w-4 shrink-0"
                        style={{ color: "var(--accent-text)" }}
                      />
                    )}
                  </div>
                  <p className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                    {t.desc}
                  </p>
                </div>
              </button>
            );
          })}
        </div>

        {/* 5 Curated Accent Swatches */}
        <div className="flex flex-wrap items-center justify-between gap-3 pt-1 border-t border-[var(--border-subtle)]">
          <div>
            <div className="text-[12.5px] font-medium text-[var(--text-primary)]">
              Màu nhấn chủ đạo (Accent Color)
            </div>
            <div className="text-[11.5px] text-[var(--text-muted)]">
              Đồng bộ cho nút chính, tab đang chọn, AI Command Bar và Floating
              HUD.
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {ACCENT_SWATCHES.map((acc) => {
              const active = snapshot.ui_accent === acc.id;
              return (
                <button
                  key={acc.id}
                  type="button"
                  onClick={() =>
                    void onUpdatePreferences({ ui_accent: acc.id })
                  }
                  className="flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[12px] font-medium transition-colors cursor-pointer"
                  style={
                    active
                      ? {
                          backgroundColor: "var(--accent-soft)",
                          borderColor: "var(--accent-border)",
                          color: "var(--text-primary)",
                        }
                      : {
                          backgroundColor: "var(--bg-recessed)",
                          borderColor: "var(--border-subtle)",
                          color: "var(--text-secondary)",
                        }
                  }
                >
                  <span
                    className="h-3 w-3 rounded-full shrink-0"
                    style={{ backgroundColor: acc.swatch }}
                  />
                  <span>{acc.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </SurfaceCard>

      {/* 3. Windows System, RAM & Updates */}
      <SettingGroup
        title="Hệ thống Windows, Quyền Quản trị & Bộ nhớ"
        rightSlot={
          snapshot.is_admin ? (
            <StatusPill tone="ok">
              <ShieldCheck className="h-3.5 w-3.5" />
              <span>Administrator (Gõ mọi ứng dụng)</span>
            </StatusPill>
          ) : (
            <Button
              size="sm"
              variant="secondary"
              onClick={async () => {
                try {
                  await minkeyApi.relaunchAsAdmin();
                } catch (err) {
                  notify(String(err), false);
                }
              }}
            >
              <ShieldAlert
                className="h-3.5 w-3.5"
                style={{ color: "var(--status-warn)" }}
              />
              <span>Khởi động lại quyền Admin</span>
            </Button>
          )
        }
      >
        <SwitchRow
          checked={snapshot.eco_ram_mode}
          onChange={(next) => void onUpdatePreferences({ eco_ram_mode: next })}
          label="Chế độ Eco RAM tối đa (Huỷ WebView2 khi đóng xuống khay)"
          description="Mặc định dùng Smart Suspend (CPU 0%, mở lại < 0.1s). Bật Eco RAM trên máy 4 GB để giải phóng RAM về ~10 MB khi đóng cửa sổ."
          badge={
            <StatusPill tone={snapshot.eco_ram_mode ? "ok" : "neutral"}>
              {snapshot.eco_ram_mode ? "Eco ~10MB" : "Smart Suspend"}
            </StatusPill>
          }
        />

        <SwitchRow
          checked={snapshot.auto_start_enabled}
          onChange={async (next) => {
            try {
              const snap = await minkeyApi.setAutoStart(next);
              onSnapshotUpdated(snap);
              if (next) {
                notify(
                  snap.auto_start_elevated
                    ? "Đã bật tự khởi động cùng Windows với quyền Administrator (Task Scheduler không UAC)!"
                    : "Đã bật tự động khởi động MinKey cùng Windows!"
                );
              } else {
                notify("Đã tắt tự động khởi động cùng Windows.");
              }
            } catch (err) {
              notify(String(err), false);
            }
          }}
          label="Khởi động MinKey tự động cùng Windows"
          description="Tự chạy sẵn sàng ngay khi đăng nhập máy tính (dùng Task Scheduler 2.0 COM khi bật quyền Admin trong Program Files)."
          badge={
            snapshot.auto_start_enabled ? (
              <StatusPill
                tone={snapshot.auto_start_needs_sync ? "warn" : "ok"}
              >
                {snapshot.auto_start_needs_sync
                  ? "Chưa đồng bộ OS"
                  : snapshot.auto_start_elevated
                    ? "Admin Task"
                    : "User Run"}
              </StatusPill>
            ) : undefined
          }
        />

        {snapshot.auto_start_enabled && snapshot.auto_start_needs_sync && (
          <div className="setting-row px-4 py-3">
            <InlineBanner
              tone="warn"
              rightSlot={
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={syncingAutoStart}
                  onClick={async () => {
                    setSyncingAutoStart(true);
                    try {
                      const snap = await minkeyApi.syncAutoStart();
                      onSnapshotUpdated(snap);
                      notify("Đã đồng bộ cấu hình tự khởi động Windows!");
                    } catch (err) {
                      notify(String(err), false);
                    } finally {
                      setSyncingAutoStart(false);
                    }
                  }}
                >
                  {syncingAutoStart ? (
                    <Loader2 className="h-3.5 w-3.5 mk-spinner" />
                  ) : (
                    <RefreshCw className="h-3.5 w-3.5" />
                  )}
                  <span>Đồng bộ ngay</span>
                </Button>
              }
            >
              <div className="font-semibold">
                Cấu hình khởi động trên Windows đang lệch so với tuỳ chọn
              </div>
              <div className="text-[11.5px] opacity-90">
                {[
                  snapshot.start_minimized_to_tray &&
                  !snapshot.auto_start_minimized &&
                  !snapshot.auto_start_task_access_denied
                    ? "Thiếu cờ --minimized"
                    : null,
                  snapshot.auto_start_duplicate_run
                    ? "Trùng mục HKCU Run"
                    : null,
                  snapshot.auto_elevate_admin &&
                  snapshot.can_use_elevated_auto_start &&
                  !snapshot.auto_start_elevated
                    ? "Đang dùng Registry cũ thay vì Admin Task"
                    : null,
                ]
                  .filter(Boolean)
                  .join(" · ") || "Nhấn đồng bộ để cập nhật Windows Task Scheduler."}
              </div>
            </InlineBanner>
          </div>
        )}

        <SwitchRow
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
                  ? "MinKey sẽ chạy ẩn hoàn toàn dưới khay hệ thống khi mở máy."
                  : "MinKey sẽ mở sẵn cửa sổ Dashboard khi khởi động cùng Windows."
              );
            } catch (err) {
              notify(String(err), false);
            }
          }}
          label="Chạy ẩn dưới khay hệ thống khi tự khởi động"
          description="Không hiện cửa sổ Dashboard lúc mở máy — chỉ hiển thị biểu tượng V/E dưới System Tray."
        />

        <SwitchRow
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
                    ? "Đã bật tự động quyền Administrator."
                    : "Đã bật tự nâng quyền khi mở thủ công (Task Scheduler Admin yêu cầu cài vào C:\\Program Files)."
                  : "Đã tắt tự động nâng quyền Administrator."
              );
            } catch (err) {
              notify(String(err), false);
            }
          }}
          label="Tự động chạy với quyền Administrator"
          description={
            snapshot.can_use_elevated_auto_start
              ? "Gõ tiếng Việt mượt trong mọi cửa sổ quyền Admin (Terminal, Regedit, Game) không hỏi UAC khi mở máy."
              : "Đang chạy bản Portable: Task Scheduler Admin khi khởi động chỉ hỗ trợ khi cài vào C:\\Program Files."
          }
        />

        <SwitchRow
          checked={snapshot.auto_check_updates}
          onChange={async (next) => {
            try {
              const snap = await minkeyApi.setAutoCheckUpdates(next);
              onSnapshotUpdated(snap);
              notify(
                next
                  ? "Đã bật tự động kiểm tra bản cập nhật mới ở tầng nền."
                  : "Đã tắt tự động kiểm tra cập nhật nền."
              );
            } catch (err) {
              notify(String(err), false);
            }
          }}
          label="Tự động kiểm tra & thông báo phiên bản mới"
          description="Kiểm tra định kỳ từ GitHub Releases và xác thực chữ ký mật mã Ed25519 trước khi cập nhật."
        />
      </SettingGroup>

      {/* 4. About & Attribution Card */}
      <SurfaceCard className="flex flex-wrap items-center justify-between gap-4">
        <div className="flex items-center gap-3.5">
          <MinKeyLogo size={42} lite={isLite} />
          <div>
            <div className="flex items-center gap-2">
              <h3 className="text-[14px] font-semibold text-[var(--text-primary)]">
                MinKey — Bộ gõ Tiếng Việt Thế hệ Mới
              </h3>
              <StatusPill tone="accent" className="font-mono">
                v{snapshot.app_version}
              </StatusPill>
            </div>
            <p className="mt-0.5 text-[12px] text-[var(--text-secondary)]">
              Thiết kế & Phát triển bởi{" "}
              <strong className="font-semibold text-[var(--text-primary)]">
                Quốc Minh
              </strong>{" "}
              · Rust Core · Tauri v2 · Ed25519 OTA
            </p>
          </div>
        </div>

        <div className="flex flex-col items-start sm:items-end gap-1.5">
          <Button
            size="sm"
            variant="secondary"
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
                  const msg = `Bạn đang dùng phiên bản mới nhất (v${snapshot.app_version}).`;
                  setUpdateCheckNote(msg);
                  notify(msg);
                }
              } catch (err) {
                const msg = String(err);
                setUpdateCheckNote(msg);
                notify(msg, false);
              } finally {
                setCheckingUpdate(false);
              }
            }}
          >
            {checkingUpdate ? (
              <Loader2 className="h-3.5 w-3.5 mk-spinner" />
            ) : (
              <Monitor className="h-3.5 w-3.5" />
            )}
            <span>
              {checkingUpdate
                ? "Đang kiểm tra..."
                : "Kiểm tra cập nhật ngay"}
            </span>
          </Button>
          {updateCheckNote && (
            <div className="max-w-xs text-left sm:text-right text-[11px] text-[var(--text-muted)]">
              {updateCheckNote}
            </div>
          )}
        </div>
      </SurfaceCard>
    </div>
  );
}
