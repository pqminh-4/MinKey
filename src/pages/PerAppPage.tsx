import { useEffect, useState } from "react";
import { AppWindow, Eye, Gamepad2, Plus, Trash2 } from "lucide-react";
import { minkeyApi } from "../api";
import {
  GlassCard,
  GlassToggle,
  SectionHeader,
} from "../components/ui/GlassPrimitives";
import type {
  AppInputRule,
  ForegroundAppInfo,
  PlatformSettings,
} from "../types";

interface PerAppPageProps {
  platform: PlatformSettings;
  recentApps: ForegroundAppInfo[];
  appIcons: Record<string, string>;
  onUpdatePlatform: (plat: PlatformSettings) => void;
}

const RULE_OPTIONS: Array<{ id: AppInputRule; label: string }> = [
  { id: "remember_last", label: "Nhớ trạng thái gần nhất" },
  { id: "force_vietnamese", label: "Luôn bật Tiếng Việt (VI)" },
  { id: "force_english", label: "Luôn chuyển Tiếng Anh (EN)" },
  { id: "bypass_hook", label: "Ngắt Hook (Game / Raw)" },
];

function extractNormalizedExeName(raw: string): string {
  const unquoted = raw.trim().replace(/^["']+|["']+$/g, "");
  if (!unquoted) return "";
  const parts = unquoted.split(/[\\/]/);
  const base = (parts[parts.length - 1] ?? "").trim().toLowerCase();
  if (!base) return "";
  return base.endsWith(".exe") ? base : `${base}.exe`;
}

const iconMemoryCache = new Map<string, string>();
const iconRequestedExes = new Set<string>();

export function PerAppPage({
  platform,
  recentApps,
  appIcons,
  onUpdatePlatform,
}: PerAppPageProps) {
  const [customExe, setCustomExe] = useState("");
  const [lazyIcons, setLazyIcons] = useState<Record<string, string>>(() =>
    Object.fromEntries(iconMemoryCache)
  );

  // Lazily extract .exe icons ONLY while PerAppPage is mounted (off the Dashboard cold-boot path!)
  useEffect(() => {
    let cancelled = false;
    const missing: Array<[string, string]> = [];
    for (const app of recentApps) {
      const key = app.exe_name.toLowerCase();
      if (
        !key ||
        !app.exe_path ||
        appIcons[app.exe_name] ||
        appIcons[key] ||
        iconMemoryCache.has(key) ||
        iconRequestedExes.has(key)
      ) {
        continue;
      }
      iconRequestedExes.add(key);
      missing.push([key, app.exe_path]);
    }
    if (missing.length === 0) return;

    void minkeyApi
      .getAppIcons(missing)
      .then((fetched) => {
        if (Object.keys(fetched).length === 0) return;
        for (const [k, v] of Object.entries(fetched)) {
          iconMemoryCache.set(k.toLowerCase(), v);
        }
        if (!cancelled) {
          setLazyIcons(Object.fromEntries(iconMemoryCache));
        }
      })
      .catch(() => {
        for (const [k] of missing) {
          iconRequestedExes.delete(k);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [recentApps, appIcons]);

  const setRuleForExe = (exe: string, rule: AppInputRule) => {
    const key = exe.trim().toLowerCase();
    if (!key) return;
    const nextRules: Record<string, AppInputRule> = {};
    for (const [k, v] of Object.entries(platform.per_app_rules)) {
      if (k.toLowerCase() !== key) {
        nextRules[k] = v;
      }
    }
    nextRules[key] = rule;
    onUpdatePlatform({ ...platform, per_app_rules: nextRules });
  };

  const removeRuleForExe = (exe: string) => {
    const targetLower = exe.trim().toLowerCase();
    const nextRules: Record<string, AppInputRule> = {};
    for (const [k, v] of Object.entries(platform.per_app_rules)) {
      if (k.toLowerCase() !== targetLower) {
        nextRules[k] = v;
      }
    }
    onUpdatePlatform({ ...platform, per_app_rules: nextRules });
  };

  const handleAddCustom = () => {
    const exeName = extractNormalizedExeName(customExe);
    if (!exeName) return;
    setRuleForExe(exeName, "force_english");
    setCustomExe("");
  };

  const ruleMapLower = new Map<string, AppInputRule>();
  for (const [k, v] of Object.entries(platform.per_app_rules)) {
    ruleMapLower.set(k.toLowerCase(), v);
  }

  const allExeNames = Array.from(
    new Set([
      ...Array.from(ruleMapLower.keys()),
      ...recentApps.map((a) => a.exe_name.toLowerCase()),
    ])
  ).filter(Boolean);

  return (
    <div className="space-y-6">
      <SectionHeader
        title="Smart Per-App, Floating HUD & Game Mode"
        subtitle="Tự động chuyển đổi Việt / Anh theo từng ứng dụng kèm huy hiệu kính mờ nổi cạnh con trỏ soạn thảo."
        rightSlot={
          <button
            type="button"
            onClick={() => void minkeyApi.previewFloatingHud().catch(() => {})}
            className="flex items-center gap-1.5 rounded-xl border border-cyan-400/35 bg-cyan-500/15 px-3 py-1.5 text-xs font-medium text-cyan-200 hover:bg-cyan-500/25 transition-colors cursor-pointer"
          >
            <Eye className="h-3.5 w-3.5" />
            <span>Xem thử Floating HUD</span>
          </button>
        }
      />

      <GlassCard className="space-y-3">
        <GlassToggle
          checked={platform.smart_per_app_enabled}
          onChange={(next) =>
            onUpdatePlatform({ ...platform, smart_per_app_enabled: next })
          }
          label="Tự động ghi nhớ & chuyển chế độ theo từng ứng dụng"
          description="Ví dụ: để EN ở VS Code/Terminal và VI ở Zalo/Chrome — MinKey tự chuyển ngay khi Alt + Tab."
          badge="Smart"
        />
        <GlassToggle
          checked={platform.show_floating_hud}
          onChange={(next) =>
            onUpdatePlatform({ ...platform, show_floating_hud: next })
          }
          label="Hiển thị huy hiệu Floating Caret HUD khi đổi chế độ"
          description="Viên nang kính mờ 60fps nổi cạnh con trỏ văn bản, không chiếm tiêu điểm cửa sổ (WS_EX_NOACTIVATE)."
          badge="HUD"
        />
        <GlassToggle
          checked={platform.game_fullscreen_bypass}
          onChange={(next) =>
            onUpdatePlatform({ ...platform, game_fullscreen_bypass: next })
          }
          label="Game Mode: Tự động Bypass khi phát hiện cửa sổ Toàn màn hình"
          description="Tránh hoàn toàn việc biến đổi phím W, A, S, D và ẩn HUD khi đang chơi game Fullscreen."
          badge="Gaming"
        />
      </GlassCard>

      {/* Per-App Rule List with Real .exe Icons */}
      <GlassCard className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <AppWindow className="h-4 w-4 text-cyan-400" />
            <h3 className="text-sm font-semibold text-white">
              Quy tắc riêng cho từng phần mềm ({allExeNames.length})
            </h3>
          </div>

          <div className="flex items-center gap-2">
            <input
              type="text"
              value={customExe}
              onChange={(e) => setCustomExe(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && handleAddCustom()}
              placeholder="Tên tiến trình hoặc đường dẫn .exe"
              className="w-60 rounded-lg border border-white/12 bg-black/35 px-3 py-1.5 font-mono text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
            />
            <button
              type="button"
              onClick={handleAddCustom}
              className="flex items-center gap-1 rounded-lg bg-indigo-500/25 border border-indigo-400/35 px-3 py-1.5 text-xs font-medium text-indigo-200 hover:bg-indigo-500/40 transition-colors cursor-pointer"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>Thêm</span>
            </button>
          </div>
        </div>

        {allExeNames.length === 0 ? (
          <div className="rounded-xl border border-dashed border-white/10 py-10 text-center text-xs text-slate-400">
            Hãy chuyển qua lại vài cửa sổ trên Windows (Chrome, Notepad, VS
            Code...) để MinKey tự động nhận diện kèm Icon thật tại đây!
          </div>
        ) : (
          <div className="space-y-2">
            {allExeNames.map((exe) => {
              const info = recentApps.find(
                (a) => a.exe_name.toLowerCase() === exe
              );
              const iconUrl =
                lazyIcons[exe] ??
                appIcons[exe] ??
                (info ? lazyIcons[info.exe_name.toLowerCase()] ?? appIcons[info.exe_name] : undefined);
              const rule = ruleMapLower.get(exe) ?? "remember_last";
              const isExplicit = ruleMapLower.has(exe);

              return (
                <div
                  key={exe}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-white/[0.07] bg-white/[0.02] px-4 py-3"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-slate-800/90 border border-white/10 overflow-hidden p-1">
                      {rule === "bypass_hook" ? (
                        <Gamepad2 className="h-4 w-4 text-amber-400" />
                      ) : iconUrl ? (
                        <img
                          src={iconUrl}
                          alt={exe}
                          className="h-full w-full object-contain"
                        />
                      ) : (
                        <span className="font-mono text-xs font-bold uppercase text-cyan-300">
                          {exe.slice(0, 2)}
                        </span>
                      )}
                    </div>
                    <div className="min-w-0">
                      <div className="font-mono text-xs font-semibold text-white">
                        {exe}
                      </div>
                      <div className="truncate text-[11px] text-slate-400 max-w-xs">
                        {info?.window_title || "Quy tắc tuỳ chỉnh"}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-2">
                    <select
                      value={rule}
                      onChange={(e) =>
                        setRuleForExe(exe, e.target.value as AppInputRule)
                      }
                      className="rounded-lg border border-white/12 bg-slate-900/90 px-2.5 py-1.5 text-xs text-slate-200 focus:border-cyan-400 focus:outline-none"
                    >
                      {RULE_OPTIONS.map((opt) => (
                        <option
                          key={opt.id}
                          value={opt.id}
                          className="bg-slate-900"
                        >
                          {opt.label}
                        </option>
                      ))}
                    </select>

                    {isExplicit && (
                      <button
                        type="button"
                        onClick={() => removeRuleForExe(exe)}
                        title="Đặt về mặc định"
                        className="rounded-lg p-1.5 text-slate-400 hover:bg-rose-500/15 hover:text-rose-300 transition-colors cursor-pointer"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </GlassCard>
    </div>
  );
}
