import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  Eraser,
  Gauge,
  Layers,
  RefreshCw,
  ShieldCheck,
  TerminalSquare,
  Zap,
} from "lucide-react";
import { minkeyApi } from "../api";
import {
  Button,
  InlineBanner,
  Keycap,
  SegmentedControl,
  SelectField,
  StatusPill,
  SurfaceCard,
} from "../components/ui/Primitives";
import { useLiveTelemetry } from "../stores/liveTelemetry";
import type {
  AppSnapshot,
  Charset,
  EngineConfig,
  InputMethod,
  SyllableBreakdown,
} from "../types";

interface OverviewPageProps {
  snapshot: AppSnapshot;
  onToggleVi: () => void;
  onUpdateEngine: (cfg: EngineConfig) => void;
  onReinstallHook: () => void;
}

const INPUT_METHOD_OPTIONS: Array<{ value: InputMethod; label: string }> = [
  { value: "telex", label: "Telex" },
  { value: "simple_telex", label: "Simple Telex" },
  { value: "vni", label: "VNI" },
  { value: "viqr", label: "VIQR" },
  { value: "custom", label: "Custom" },
];

const CHARSET_OPTIONS: Array<{ value: Charset; label: string }> = [
  { value: "unicode", label: "Unicode (Chuẩn NFC)" },
  { value: "unicode_composite", label: "Unicode Tổ hợp (NFD)" },
  { value: "vni_windows", label: "VNI Windows" },
  { value: "tcvn3", label: "TCVN3 (ABC)" },
  { value: "cp1258", label: "Windows CP1258" },
];

const TONE_LABELS: Record<string, string> = {
  ngang: "Ngang (—)",
  sac: "Sắc (´)",
  huyen: "Huyền (`)",
  hoi: "Hỏi (ˀ)",
  nga: "Ngã (~)",
  nang: "Nặng (.)",
};

const QUICK_TEST_SAMPLES = ["nghieeng", "thuowr", "thuowngr", "window", "hnay"];

export function OverviewPage({
  snapshot,
  onToggleVi,
  onUpdateEngine,
  onReinstallHook,
}: OverviewPageProps) {
  const live = useLiveTelemetry();
  const [sandboxText, setSandboxText] = useState("");
  const [inspected, setInspected] = useState<SyllableBreakdown | null>(null);
  const [clearedAtRevision, setClearedAtRevision] = useState(-1);
  const [hookRefreshedFlash, setHookRefreshedFlash] = useState(false);
  const sandboxSeqRef = useRef(0);
  const hookTimerRef = useRef<number | null>(null);

  const isVi = snapshot.engine.vietnamese_enabled;
  const isLite = snapshot.effective_performance_mode === "lite";
  const measuredLatency = live.latencyUs || snapshot.last_latency_us;

  useEffect(() => {
    return () => {
      if (hookTimerRef.current !== null) {
        window.clearTimeout(hookTimerRef.current);
      }
      void minkeyApi.setLiveTelemetryDemand(false).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (live.revision > clearedAtRevision && live.breakdown) {
      setInspected(live.breakdown);
    }
  }, [live.breakdown, live.revision, clearedAtRevision]);

  const handleSandboxChange = async (val: string) => {
    setSandboxText(val);
    const seq = ++sandboxSeqRef.current;
    if (!val.trim() || /\s$/.test(val)) {
      setClearedAtRevision(live.revision);
      setInspected(null);
      return;
    }
    try {
      const res = await minkeyApi.inspectSandboxWord(val);
      if (seq === sandboxSeqRef.current) {
        setInspected(res.last_word_breakdown);
      }
    } catch {
      // Ignore transient inspection errors while typing
    }
  };

  const triggerReinstallHook = () => {
    onReinstallHook();
    setHookRefreshedFlash(true);
    if (hookTimerRef.current !== null) {
      window.clearTimeout(hookTimerRef.current);
    }
    hookTimerRef.current = window.setTimeout(
      () => setHookRefreshedFlash(false),
      1800
    );
  };

  const liveVisible = live.revision > clearedAtRevision;
  const activeAst = inspected ?? (liveVisible ? live.breakdown : null);
  const activeLiveWord = liveVisible ? live.word : "";

  return (
    <div className="space-y-4">
      {/* Primary Hero Control Strip */}
      <SurfaceCard className="p-5">
        <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-5">
          {/* Left: Mode Toggle + Input Method Switcher */}
          <div className="flex items-start sm:items-center gap-4 min-w-0">
            <button
              type="button"
              onClick={onToggleVi}
              title="Nhấn để chuyển nhanh chế độ Tiếng Việt / Tiếng Anh"
              className="flex h-16 w-16 shrink-0 flex-col items-center justify-center rounded-2xl border transition-transform active:scale-[0.97] cursor-pointer"
              style={
                isVi
                  ? {
                      backgroundColor: "var(--accent)",
                      borderColor: "var(--accent)",
                      color: "var(--accent-fg)",
                    }
                  : {
                      backgroundColor: "var(--bg-elevated)",
                      borderColor: "var(--border-default)",
                      color: "var(--text-primary)",
                    }
              }
            >
              <span className="font-mono text-2xl font-bold leading-none">
                {isVi ? "VI" : "EN"}
              </span>
              <span className="mt-1 flex items-center gap-1 text-[9.5px] font-semibold uppercase tracking-wider opacity-90">
                <span
                  className="h-1.5 w-1.5 rounded-full"
                  style={{
                    backgroundColor: isVi ? "#86efac" : "var(--text-muted)",
                  }}
                />
                {isVi ? "Bật" : "Tắt"}
              </span>
            </button>

            <div className="min-w-0 space-y-2.5">
              <div>
                <h1 className="text-[16.5px] font-semibold tracking-[-0.015em] text-[var(--text-primary)] leading-snug">
                  {isVi
                    ? "Đang bật gõ Tiếng Việt"
                    : "Đang ở chế độ Tiếng Anh"}
                </h1>
                <p className="mt-0.5 text-[12px] text-[var(--text-secondary)]">
                  Nhấn <Keycap>Ctrl + Shift</Keycap> hoặc{" "}
                  <Keycap>Alt + Z</Keycap> để chuyển nhanh ở mọi ứng dụng.
                </p>
              </div>

              <SegmentedControl
                size="sm"
                ariaLabel="Chọn kiểu gõ nhanh"
                value={snapshot.engine.input_method}
                onChange={(method) =>
                  onUpdateEngine({ ...snapshot.engine, input_method: method })
                }
                options={INPUT_METHOD_OPTIONS}
              />
            </div>
          </div>

          {/* Right: System Charset & Tone Rule */}
          <div className="flex flex-col gap-2 lg:w-60 shrink-0 lg:border-l lg:border-[var(--border-subtle)] lg:pl-5">
            <div>
              <div className="mb-1 text-[11px] font-medium text-[var(--text-muted)]">
                Bảng mã toàn hệ thống
              </div>
              <SelectField
                size="sm"
                align="right"
                ariaLabel="Chọn bảng mã xuất toàn hệ thống"
                value={snapshot.engine.charset}
                onChange={(charset) =>
                  onUpdateEngine({ ...snapshot.engine, charset })
                }
                options={CHARSET_OPTIONS}
              />
            </div>

            <div className="flex items-center justify-between gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-recessed)] px-2.5 py-1.5 text-[11.5px]">
              <span className="text-[var(--text-muted)] shrink-0">
                Đặt dấu
              </span>
              <button
                type="button"
                onClick={() =>
                  onUpdateEngine({
                    ...snapshot.engine,
                    tone_style:
                      snapshot.engine.tone_style === "modern"
                        ? "traditional"
                        : "modern",
                  })
                }
                className="font-medium hover:underline cursor-pointer truncate"
                style={{ color: "var(--accent-text)" }}
              >
                {snapshot.engine.tone_style === "modern"
                  ? "Chuẩn mới (hoà, thuỷ)"
                  : "Chuẩn cũ (hòa, thủy)"}
              </button>
            </div>
          </div>
        </div>
      </SurfaceCard>

      {/* Active Bypass Notice */}
      {snapshot.bypass_reason && (
        <InlineBanner
          tone="warn"
          rightSlot={
            <Button size="sm" variant="secondary" onClick={triggerReinstallHook}>
              <RefreshCw className="h-3.5 w-3.5" />
              <span>Làm mới Hook</span>
            </Button>
          }
        >
          <div className="flex items-center gap-2">
            <AlertTriangle className="h-4 w-4 shrink-0" />
            <span>
              Bộ gõ đang tạm ngắt Hook vì{" "}
              <strong>{snapshot.bypass_reason}</strong>.
            </span>
          </div>
        </InlineBanner>
      )}

      {/* Unified 4-Column Telemetry Strip (replaces 4 heavy stacked cards) */}
      <SurfaceCard padded={false} className="overflow-hidden">
        <div className="grid grid-cols-2 lg:grid-cols-4 divide-y lg:divide-y-0 divide-x divide-[var(--border-subtle)]">
          {/* Hook Latency */}
          <div className="p-3.5">
            <div className="flex items-center justify-between gap-2">
              <span className="flex items-center gap-1.5 text-[11.5px] font-medium text-[var(--text-muted)]">
                <Gauge
                  className="h-3.5 w-3.5"
                  style={{ color: "var(--status-ok)" }}
                />
                <span>Độ trễ Hook</span>
              </span>
              <button
                type="button"
                title="Làm mới Hook bàn phím (khắc phục nếu Windows vừa khoá/Sleep)"
                onClick={triggerReinstallHook}
                className="inline-flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10.5px] font-medium transition-colors hover:bg-[var(--bg-elevated)] cursor-pointer"
                style={{ color: "var(--accent-text)" }}
              >
                <RefreshCw
                  className={`h-3 w-3 ${hookRefreshedFlash ? "mk-spinner" : ""}`}
                />
                <span>{hookRefreshedFlash ? "Đã làm mới" : "Làm mới"}</span>
              </button>
            </div>
            <div className="mt-1.5 text-[16px] font-semibold text-[var(--text-primary)]">
              {measuredLatency > 0 ? (
                <span className="font-mono tabular-nums">
                  {measuredLatency} µs
                </span>
              ) : (
                "Sẵn sàng"
              )}
            </div>
            <div className="mt-0.5 text-[11px] text-[var(--text-muted)] truncate">
              {(snapshot.hook_reinstall_count ?? 0) > 0 ||
              (snapshot.stuck_mod_recoveries ?? 0) > 0
                ? `Tự hồi: ${snapshot.hook_reinstall_count ?? 0} hook · ${snapshot.stuck_mod_recoveries ?? 0} phím`
                : "Watchdog bảo vệ 24/7"}
            </div>
          </div>

          {/* Smart English */}
          <div className="p-3.5">
            <div className="flex items-center gap-1.5 text-[11.5px] font-medium text-[var(--text-muted)]">
              <ShieldCheck
                className="h-3.5 w-3.5"
                style={{ color: "var(--accent-text)" }}
              />
              <span>Khôi phục Tiếng Anh</span>
            </div>
            <div className="mt-1.5 text-[16px] font-semibold text-[var(--text-primary)]">
              {snapshot.engine.smart_english_restore ? "Đang bật" : "Đang tắt"}
            </div>
            <div className="mt-0.5 text-[11px] text-[var(--text-muted)] truncate">
              Bảo toàn window, raw, code...
            </div>
          </div>

          {/* Snippets */}
          <div className="p-3.5">
            <div className="flex items-center gap-1.5 text-[11.5px] font-medium text-[var(--text-muted)]">
              <Zap
                className="h-3.5 w-3.5"
                style={{ color: "var(--accent-text)" }}
              />
              <span>Kho gõ tắt động</span>
            </div>
            <div className="mt-1.5 text-[16px] font-semibold text-[var(--text-primary)]">
              <span className="font-mono tabular-nums">
                {snapshot.snippets.filter((s) => s.enabled).length}
              </span>{" "}
              mẫu
            </div>
            <div className="mt-0.5 text-[11px] text-[var(--text-muted)] truncate">
              Hỗ trợ biến ngày giờ & con trỏ
            </div>
          </div>

          {/* Smart Per-App */}
          <div className="p-3.5">
            <div className="flex items-center gap-1.5 text-[11.5px] font-medium text-[var(--text-muted)]">
              <Layers
                className="h-3.5 w-3.5"
                style={{ color: "var(--accent-text)" }}
              />
              <span>Smart Per-App</span>
            </div>
            <div className="mt-1.5 text-[16px] font-semibold text-[var(--text-primary)]">
              {snapshot.platform.smart_per_app_enabled
                ? "Tự động"
                : "Thủ công"}
            </div>
            <div className="mt-0.5 text-[11px] text-[var(--text-muted)] truncate">
              {snapshot.recent_apps.length} ứng dụng đã nhận diện
            </div>
          </div>
        </div>
      </SurfaceCard>

      {/* Integrated Live Sandbox & Phonological AST Inspector */}
      <SurfaceCard padded={false} className="overflow-hidden">
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-4 py-3">
          <div className="flex items-center gap-2 min-w-0">
            <TerminalSquare
              className="h-4 w-4 shrink-0"
              style={{ color: "var(--accent-text)" }}
            />
            <h2 className="text-[13px] font-semibold text-[var(--text-primary)] truncate">
              Gõ thử trực tiếp & Phân tích âm tiết
            </h2>
            {activeLiveWord && (
              <StatusPill tone="accent" className="font-mono">
                {activeLiveWord}
              </StatusPill>
            )}
          </div>

          <div className="flex items-center gap-2">
            {isLite && (
              <span className="hidden sm:inline text-[11px] text-[var(--text-muted)]">
                Chỉ bật soi phím khi trỏ vào khung
              </span>
            )}
            {(sandboxText || activeAst) && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  sandboxSeqRef.current += 1;
                  setSandboxText("");
                  setInspected(null);
                  setClearedAtRevision(live.revision);
                }}
              >
                <Eraser className="h-3.5 w-3.5" />
                <span>Xoá</span>
              </Button>
            )}
          </div>
        </div>

        <div className="p-4">
          <textarea
            rows={3}
            value={sandboxText}
            onFocus={() => {
              if (isLite) {
                void minkeyApi.setLiveTelemetryDemand(true).catch(() => {});
              }
            }}
            onBlur={() => {
              if (isLite) {
                void minkeyApi.setLiveTelemetryDemand(false).catch(() => {});
              }
            }}
            onChange={(e) => void handleSandboxChange(e.target.value)}
            placeholder="Gõ thử tại đây: Xin chaof Tieengs Vieetj! Minhf ddang code function xuwr lys string trong window vaof hnay..."
            className="control-input w-full resize-none rounded-lg px-3.5 py-2.5 text-[13.5px] leading-relaxed"
          />

          <div className="mt-2.5 flex flex-wrap items-center gap-1.5 text-[11.5px] text-[var(--text-muted)]">
            <span>Thử nhanh:</span>
            {QUICK_TEST_SAMPLES.map((sample) => (
              <button
                key={sample}
                type="button"
                onClick={() => void handleSandboxChange(sample)}
                className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-recessed)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
              >
                {sample}
              </button>
            ))}
          </div>
        </div>

        {/* Clean Hairline 5-Slot Phonological AST Strip */}
        <div className="grid grid-cols-2 sm:grid-cols-5 border-t border-[var(--border-subtle)] bg-[var(--bg-recessed)] divide-y sm:divide-y-0 divide-x divide-[var(--border-subtle)]">
          {[
            { title: "Âm đầu", val: activeAst?.initial || "—" },
            { title: "Âm đệm", val: activeAst?.medial || "—" },
            { title: "Âm chính", val: activeAst?.nucleus || "—" },
            { title: "Âm cuối", val: activeAst?.coda || "—" },
            {
              title: "Thanh điệu",
              val: activeAst ? TONE_LABELS[activeAst.tone] : "—",
            },
          ].map((slot, idx) => (
            <div key={slot.title} className="px-3 py-2.5 text-center">
              <div className="text-[10px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
                {slot.title}
              </div>
              <div
                className="mt-0.5 font-mono text-[12.5px] font-semibold truncate"
                style={{
                  color:
                    slot.val !== "—"
                      ? idx === 4
                        ? "var(--status-ok)"
                        : "var(--accent-text)"
                      : "var(--text-muted)",
                }}
              >
                {slot.val}
              </div>
            </div>
          ))}
        </div>
      </SurfaceCard>
    </div>
  );
}
