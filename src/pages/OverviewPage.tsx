import { useEffect, useRef, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Eraser,
  Gauge,
  Layers,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  TerminalSquare,
  Zap,
} from "lucide-react";
import { minkeyApi } from "../api";
import { GlassCard } from "../components/ui/GlassPrimitives";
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

const INPUT_METHODS: Array<{ id: InputMethod; label: string; badge: string }> =
  [
    { id: "telex", label: "Telex", badge: "aw ow s f" },
    { id: "simple_telex", label: "Simple Telex", badge: "Không w->ư" },
    { id: "vni", label: "VNI", badge: "1..5 6 7 8 9" },
    { id: "viqr", label: "VIQR", badge: "^ + ( ' `" },
    { id: "custom", label: "Custom", badge: "Tuỳ biến" },
  ];

const CHARSETS: Array<{ id: Charset; label: string }> = [
  { id: "unicode", label: "Unicode (Chuẩn NFC)" },
  { id: "unicode_composite", label: "Unicode Tổ hợp (NFD)" },
  { id: "vni_windows", label: "VNI Windows" },
  { id: "tcvn3", label: "TCVN3 (ABC)" },
  { id: "cp1258", label: "Windows CP1258" },
];

const TONE_LABELS: Record<string, string> = {
  ngang: "Thanh Ngang (—)",
  sac: "Thanh Sắc (´)",
  huyen: "Thanh Huyền (`)",
  hoi: "Thanh Hỏi (ˀ)",
  nga: "Thanh Ngã (~)",
  nang: "Thanh Nặng (.)",
};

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
  const measuredLatency = live.latencyUs || snapshot.last_latency_us;

  useEffect(() => {
    return () => {
      if (hookTimerRef.current !== null) {
        window.clearTimeout(hookTimerRef.current);
      }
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

  const liveVisible = live.revision > clearedAtRevision;
  const activeAst = inspected ?? (liveVisible ? live.breakdown : null);
  const activeLiveWord = liveVisible ? live.word : "";

  return (
    <div className="space-y-5">
      {/* Hero Energy Orb & Instant Mode Bar */}
      <GlassCard className="relative overflow-hidden p-6">
        <div
          className={`pointer-events-none absolute -right-16 -top-16 h-72 w-72 rounded-full transition-opacity duration-300 ${
            isVi ? "aurora-orb-glow-vi opacity-100" : "aurora-orb-glow-en opacity-60"
          }`}
        />

        <div className="relative z-10 flex flex-col md:flex-row md:items-center justify-between gap-6">
          <div className="flex items-center gap-5">
            <button
              type="button"
              onClick={onToggleVi}
              className={`relative flex h-20 w-20 shrink-0 items-center justify-center rounded-2xl border transition-all duration-150 hover:scale-[1.04] active:scale-[0.96] cursor-pointer ${
                isVi
                  ? "btn-cta-primary border-cyan-300/40 bg-gradient-to-br from-indigo-600 via-indigo-500 to-cyan-400 shadow-[0_0_36px_rgba(6,182,212,0.4)]"
                  : "border-white/15 bg-slate-800/90 shadow-inner"
              }`}
            >
              <span
                className={`font-mono text-3xl font-bold ${
                  isVi ? "preserve-white text-white" : "text-white"
                }`}
              >
                {isVi ? "VI" : "EN"}
              </span>
              <span
                className={`absolute -bottom-1.5 rounded-full px-2 py-0.5 text-[9px] font-semibold uppercase tracking-wider ${
                  isVi
                    ? "bg-emerald-400 text-slate-950"
                    : "badge-en-neutral"
                }`}
              >
                {isVi ? "Active" : "Bypass"}
              </span>
            </button>

            <div>
              <div className="flex items-center gap-2.5">
                <h2 className="text-lg font-bold text-white">
                  {isVi
                    ? "Chế độ Tiếng Việt Đang Hoạt Động"
                    : "Chế độ Tiếng Anh (Tạm Ngắt Dấu)"}
                </h2>
              </div>
              <p className="mt-1 text-xs text-slate-300 max-w-md leading-relaxed">
                Nhấn <kbd className="kbd-cap">Ctrl + Shift</kbd> hoặc{" "}
                <kbd className="kbd-cap">Alt + Z</kbd> ở bất kỳ ứng dụng nào để
                chuyển nhanh, hoặc click trực tiếp vào biểu tượng dưới System
                Tray.
              </p>

              <div className="mt-3 flex flex-wrap items-center gap-2">
                {INPUT_METHODS.map((m) => {
                  const selected = snapshot.engine.input_method === m.id;
                  return (
                    <button
                      key={m.id}
                      type="button"
                      onClick={() =>
                        onUpdateEngine({
                          ...snapshot.engine,
                          input_method: m.id,
                        })
                      }
                      className={`rounded-lg border px-3 py-1.5 text-xs font-medium transition-all cursor-pointer ${
                        selected
                          ? "border-cyan-400/45 bg-cyan-400/15 text-cyan-200 shadow-[0_0_12px_rgba(6,182,212,0.2)]"
                          : "border-white/10 bg-white/[0.03] text-slate-400 hover:border-white/20 hover:text-slate-200"
                      }`}
                    >
                      {m.label}
                    </button>
                  );
                })}
              </div>
            </div>
          </div>

          {/* Charset & Orthography Selector */}
          <div className="flex flex-col gap-2.5 min-w-[210px]">
            <label className="text-[11px] font-medium text-slate-400">
              Bảng mã xuất toàn hệ thống
            </label>
            <select
              value={snapshot.engine.charset}
              onChange={(e) =>
                onUpdateEngine({
                  ...snapshot.engine,
                  charset: e.target.value as Charset,
                })
              }
              className="rounded-xl border border-white/12 bg-slate-900/90 px-3 py-2 text-xs font-medium text-white focus:border-cyan-400 focus:outline-none"
            >
              {CHARSETS.map((c) => (
                <option key={c.id} value={c.id} className="bg-slate-900">
                  {c.label}
                </option>
              ))}
            </select>

            <div className="flex items-center justify-between rounded-xl border border-white/[0.07] bg-white/[0.02] px-3 py-1.5 text-[11px]">
              <span className="text-slate-400">Quy tắc dấu:</span>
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
                className="font-semibold text-indigo-300 hover:text-cyan-300 transition-colors cursor-pointer"
              >
                {snapshot.engine.tone_style === "modern"
                  ? "Chuẩn mới (hoà, thuỷ)"
                  : "Chuẩn cũ (hòa, thủy)"}
              </button>
            </div>
          </div>
        </div>
      </GlassCard>

      {snapshot.bypass_reason && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-400/35 bg-amber-500/12 px-4 py-2.5 text-xs text-amber-100">
          <div className="flex items-center gap-2">
            <AlertTriangle className="h-4 w-4 shrink-0 text-amber-300" />
            <span>
              Bộ gõ đang tạm ngắt Hook vì{" "}
              <strong className="text-amber-200">{snapshot.bypass_reason}</strong>.
            </span>
          </div>
          <button
            type="button"
            onClick={() => {
              onReinstallHook();
              setHookRefreshedFlash(true);
              if (hookTimerRef.current !== null) window.clearTimeout(hookTimerRef.current);
              hookTimerRef.current = window.setTimeout(() => setHookRefreshedFlash(false), 2000);
            }}
            className="flex items-center gap-1.5 rounded-lg border border-amber-300/40 bg-amber-400/20 px-2.5 py-1 text-[11px] font-semibold text-amber-100 hover:bg-amber-400/30 cursor-pointer"
          >
            <RefreshCw className="h-3 w-3" />
            <span>Làm mới Hook ngay</span>
          </button>
        </div>
      )}

      {/* 4 Telemetry Metrics */}
      <div className="grid grid-cols-2 lg:grid-cols-4 gap-3.5">
        <GlassCard className="p-4">
          <div className="flex items-center justify-between text-slate-400">
            <span className="text-[11px] font-medium">Độ trễ Hook & Watchdog</span>
            <button
              type="button"
              title="Làm mới Hook bàn phím (khắc phục nếu Windows vừa khoá/Sleep)"
              onClick={() => {
                onReinstallHook();
                setHookRefreshedFlash(true);
                if (hookTimerRef.current !== null) window.clearTimeout(hookTimerRef.current);
                hookTimerRef.current = window.setTimeout(() => setHookRefreshedFlash(false), 2000);
              }}
              className="flex items-center gap-1 rounded-md px-1.5 py-0.5 text-[10px] font-medium text-emerald-300 hover:bg-emerald-500/15 transition-colors cursor-pointer"
            >
              <RefreshCw className={`h-3 w-3 ${hookRefreshedFlash ? "animate-spin" : ""}`} />
              <span>{hookRefreshedFlash ? "Đã làm mới" : "Làm mới"}</span>
            </button>
          </div>
          <div className="mt-2 font-mono text-lg font-bold text-white flex items-center gap-2">
            <Gauge className="h-4 w-4 text-emerald-400 shrink-0" />
            <span>{measuredLatency > 0 ? `${measuredLatency} µs` : "Sẵn sàng"}</span>
          </div>
          <div className="mt-0.5 text-[10px] text-emerald-400">
            {((snapshot.hook_reinstall_count ?? 0) > 0 || (snapshot.stuck_mod_recoveries ?? 0) > 0)
              ? `Tự phục hồi: ${snapshot.hook_reinstall_count ?? 0} hook · ${snapshot.stuck_mod_recoveries ?? 0} kẹt phím`
              : "Watchdog tự bảo vệ Hook 24/7"}
          </div>
        </GlassCard>

        <GlassCard className="p-4">
          <div className="flex items-center justify-between text-slate-400">
            <span className="text-[11px] font-medium">Khôi phục Tiếng Anh</span>
            <ShieldCheck className="h-4 w-4 text-cyan-400" />
          </div>
          <div className="mt-2 text-lg font-bold text-white">
            {snapshot.engine.smart_english_restore ? "Đang Bật" : "Đang Tắt"}
          </div>
          <div className="mt-0.5 text-[10px] text-slate-400">
            Bảo toàn window, raw, code...
          </div>
        </GlassCard>

        <GlassCard className="p-4">
          <div className="flex items-center justify-between text-slate-400">
            <span className="text-[11px] font-medium">Kho Gõ Tắt Động</span>
            <Zap className="h-4 w-4 text-indigo-400" />
          </div>
          <div className="mt-2 font-mono text-lg font-bold text-white">
            {snapshot.snippets.filter((s) => s.enabled).length} mẫu
          </div>
          <div className="mt-0.5 text-[10px] text-slate-400">
            Hỗ trợ biến ngày giờ & con trỏ
          </div>
        </GlassCard>

        <GlassCard className="p-4">
          <div className="flex items-center justify-between text-slate-400">
            <span className="text-[11px] font-medium">Smart Per-App</span>
            <Layers className="h-4 w-4 text-violet-400" />
          </div>
          <div className="mt-2 text-lg font-bold text-white">
            {snapshot.platform.smart_per_app_enabled ? "Tự Động" : "Thủ Công"}
          </div>
          <div className="mt-0.5 text-[10px] text-slate-400">
            {snapshot.recent_apps.length} ứng dụng đã nhận diện
          </div>
        </GlassCard>
      </div>

      {/* Interactive Live Sandbox + Morphological Syllable AST Inspector */}
      <GlassCard className="p-5 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2.5">
            <TerminalSquare className="h-4 w-4 text-cyan-400" />
            <div>
              <h3 className="text-sm font-semibold text-white">
                Không gian Gõ thử Trực tiếp & Bộ soi Hình vị Âm tiết
              </h3>
              <p className="text-[11px] text-slate-400">
                Gõ trực tiếp bên dưới để kiểm tra cảm giác phím thực tế và quan
                sát cấu trúc phân tách âm tiết tiếng Việt thời gian thực.
              </p>
            </div>
          </div>

          {(sandboxText || activeAst) && (
            <button
              type="button"
              onClick={() => {
                sandboxSeqRef.current += 1;
                setSandboxText("");
                setInspected(null);
                setClearedAtRevision(live.revision);
              }}
              className="flex items-center gap-1.5 rounded-lg border border-white/10 bg-white/[0.04] px-2.5 py-1 text-[11px] text-slate-300 hover:bg-white/10 transition-colors cursor-pointer"
            >
              <Eraser className="h-3.5 w-3.5" />
              <span>Xoá khung thử</span>
            </button>
          )}
        </div>

        <textarea
          rows={3}
          value={sandboxText}
          onChange={(e) => void handleSandboxChange(e.target.value)}
          placeholder="Gõ thử tại đây: Xin chaof Tieengs Vieetj! Minhf ddang code function xuwr lys string trong window vaof hnay..."
          className="w-full resize-none rounded-xl border border-white/12 bg-black/35 px-4 py-3 text-sm text-white placeholder-slate-500 focus:border-cyan-400/60 focus:outline-none leading-relaxed"
        />

        {/* Morphological 5-Slot Syllable AST Bar */}
        <div className="rounded-xl border border-white/[0.07] bg-black/25 p-3.5">
          <div className="flex items-center justify-between mb-2.5">
            <div className="flex items-center gap-2 text-[11px] font-medium text-slate-300">
              <Sparkles className="h-3.5 w-3.5 text-indigo-400" />
              <span>Phân tích cấu trúc âm tiết (Phonological AST)</span>
            </div>
            {activeLiveWord && (
              <span className="rounded-md bg-indigo-500/20 border border-indigo-400/30 px-2 py-0.5 font-mono text-[11px] text-indigo-200">
                Đang gõ: {activeLiveWord}
              </span>
            )}
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-5 gap-2.5">
            {[
              {
                title: "Âm đầu",
                val: activeAst?.initial || "—",
                accent: "text-cyan-300",
              },
              {
                title: "Âm đệm",
                val: activeAst?.medial || "—",
                accent: "text-sky-300",
              },
              {
                title: "Âm chính",
                val: activeAst?.nucleus || "—",
                accent: "text-indigo-300",
              },
              {
                title: "Âm cuối",
                val: activeAst?.coda || "—",
                accent: "text-violet-300",
              },
              {
                title: "Thanh điệu",
                val: activeAst ? TONE_LABELS[activeAst.tone] : "—",
                accent: "text-emerald-300",
              },
            ].map((slot) => (
              <div
                key={slot.title}
                className="rounded-lg border border-white/[0.06] bg-white/[0.02] px-3 py-2 text-center"
              >
                <div className="text-[10px] uppercase tracking-wider text-slate-500">
                  {slot.title}
                </div>
                <div
                  className={`mt-1 font-mono text-xs font-semibold ${slot.accent}`}
                >
                  {slot.val}
                </div>
              </div>
            ))}
          </div>

          <div className="mt-3 flex flex-wrap items-center gap-2 text-[11px] text-slate-400">
            <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400 shrink-0" />
            <span>
              Gợi ý thử nghiệm nhanh:{" "}
              <code className="text-slate-200">nghieeng</code>,{" "}
              <code className="text-slate-200">luwu</code>,{" "}
              <code className="text-slate-200">thuowr</code> vs{" "}
              <code className="text-slate-200">thuowngr</code>,{" "}
              <code className="text-slate-200">la2 + Backspace + f</code>,{" "}
              <code className="text-slate-200">window / worry / issue</code>,{" "}
              <code className="text-slate-200">vn / ko / hnay + Space</code>.
            </span>
          </div>
        </div>
      </GlassCard>
    </div>
  );
}
