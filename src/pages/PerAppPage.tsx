import { useEffect, useState } from "react";
import { AppWindow, Eye, Gamepad2, Plus, Search, Trash2 } from "lucide-react";
import { minkeyApi } from "../api";
import {
  Button,
  PageHeader,
  SelectField,
  SettingGroup,
  SurfaceCard,
  SwitchRow,
} from "../components/ui/Primitives";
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

const RULE_OPTIONS: Array<{ value: AppInputRule; label: string }> = [
  { value: "remember_last", label: "Nhớ trạng thái gần nhất" },
  { value: "force_vietnamese", label: "Luôn bật Tiếng Việt (VI)" },
  { value: "force_english", label: "Luôn chuyển Tiếng Anh (EN)" },
  { value: "bypass_hook", label: "Ngắt Hook (Game / Raw)" },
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
  const [filterQuery, setFilterQuery] = useState("");
  const [lazyIcons, setLazyIcons] = useState<Record<string, string>>(() =>
    Object.fromEntries(iconMemoryCache)
  );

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

  const visibleExes = filterQuery.trim()
    ? allExeNames.filter((exe) => {
        const q = filterQuery.trim().toLowerCase();
        const info = recentApps.find((a) => a.exe_name.toLowerCase() === exe);
        return (
          exe.includes(q) ||
          (info?.window_title.toLowerCase().includes(q) ?? false)
        );
      })
    : allExeNames;

  return (
    <div className="space-y-5">
      <PageHeader
        title="Smart Per-App, Floating HUD & Game Mode"
        subtitle="Tự chuyển Việt / Anh theo từng phần mềm kèm huy hiệu nổi cạnh con trỏ văn bản."
        rightSlot={
          <Button
            size="sm"
            variant="secondary"
            onClick={() => void minkeyApi.previewFloatingHud().catch(() => {})}
          >
            <Eye className="h-3.5 w-3.5" />
            <span>Xem thử Floating HUD</span>
          </Button>
        }
      />

      <SettingGroup title="Hành vi tự động theo cửa sổ">
        <SwitchRow
          checked={platform.smart_per_app_enabled}
          onChange={(next) =>
            onUpdatePlatform({ ...platform, smart_per_app_enabled: next })
          }
          label="Tự động ghi nhớ & chuyển chế độ theo từng ứng dụng"
          description="Ví dụ: giữ Tiếng Anh ở VS Code / Terminal và Tiếng Việt ở Zalo / Chrome ngay khi Alt + Tab."
        />
        <SwitchRow
          checked={platform.show_floating_hud}
          onChange={(next) =>
            onUpdatePlatform({ ...platform, show_floating_hud: next })
          }
          label="Hiển thị huy hiệu Floating Caret HUD khi đổi chế độ"
          description="Viên nang nổi cạnh con trỏ soạn thảo, không cướp tiêu điểm (tự động tối ưu 1-frame trong chế độ Máy yếu)."
        />
        <SwitchRow
          checked={platform.game_fullscreen_bypass}
          onChange={(next) =>
            onUpdatePlatform({ ...platform, game_fullscreen_bypass: next })
          }
          label="Game Mode: Tự động Bypass khi phát hiện cửa sổ Toàn màn hình"
          description="Tránh biến đổi phím W, A, S, D và ẩn HUD khi đang chơi game Fullscreen."
        />
      </SettingGroup>

      {/* Per-App Rule List */}
      <SurfaceCard className="space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <AppWindow
              className="h-4 w-4"
              style={{ color: "var(--accent-text)" }}
            />
            <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
              Quy tắc riêng cho từng phần mềm ({allExeNames.length})
            </h2>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {allExeNames.length > 4 && (
              <div className="relative w-44">
                <Search className="pointer-events-none absolute left-2.5 top-2 h-3.5 w-3.5 text-[var(--text-muted)]" />
                <input
                  type="text"
                  value={filterQuery}
                  onChange={(e) => setFilterQuery(e.target.value)}
                  placeholder="Lọc phần mềm..."
                  className="control-input h-8 w-full rounded-lg pl-8 pr-2.5 text-[12px]"
                />
              </div>
            )}
            <input
              type="text"
              value={customExe}
              onChange={(e) => setCustomExe(e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && handleAddCustom()}
              placeholder="Tên .exe (vd: code.exe)"
              className="control-input h-8 w-48 rounded-lg px-2.5 font-mono text-[12px]"
            />
            <Button size="sm" variant="primary" onClick={handleAddCustom}>
              <Plus className="h-3.5 w-3.5" />
              <span>Thêm</span>
            </Button>
          </div>
        </div>

        {visibleExes.length === 0 ? (
          <div className="rounded-xl border border-dashed border-[var(--border-default)] bg-[var(--bg-recessed)] py-9 px-4 text-center text-[12.5px] text-[var(--text-muted)]">
            {allExeNames.length === 0
              ? "Hãy chuyển qua lại vài cửa sổ trên Windows (Chrome, Notepad, VS Code...) để MinKey tự nhận diện kèm Icon thật tại đây."
              : `Không tìm thấy phần mềm nào khớp "${filterQuery}".`}
          </div>
        ) : (
          <div className="rounded-xl border border-[var(--border-subtle)] divide-y divide-[var(--border-subtle)] overflow-visible">
            {visibleExes.map((exe) => {
              const info = recentApps.find(
                (a) => a.exe_name.toLowerCase() === exe
              );
              const iconUrl =
                lazyIcons[exe] ??
                appIcons[exe] ??
                (info
                  ? lazyIcons[info.exe_name.toLowerCase()] ??
                    appIcons[info.exe_name]
                  : undefined);
              const rule = ruleMapLower.get(exe) ?? "remember_last";
              const isExplicit = ruleMapLower.has(exe);

              return (
                <div
                  key={exe}
                  className="perf-list-item flex flex-wrap items-center justify-between gap-3 px-3.5 py-2.5 hover:bg-[var(--bg-surface-hover)] transition-colors"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-recessed)] overflow-hidden p-1">
                      {rule === "bypass_hook" ? (
                        <Gamepad2
                          className="h-4 w-4"
                          style={{ color: "var(--status-warn)" }}
                        />
                      ) : iconUrl ? (
                        <img
                          src={iconUrl}
                          alt={exe}
                          className="h-full w-full object-contain"
                        />
                      ) : (
                        <span
                          className="font-mono text-[11px] font-bold uppercase"
                          style={{ color: "var(--accent-text)" }}
                        >
                          {exe.slice(0, 2)}
                        </span>
                      )}
                    </div>
                    <div className="min-w-0">
                      <div className="font-mono text-[12.5px] font-semibold text-[var(--text-primary)]">
                        {exe}
                      </div>
                      <div className="truncate text-[11.5px] text-[var(--text-muted)] max-w-xs">
                        {info?.window_title || "Quy tắc tuỳ chỉnh"}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <SelectField
                      size="sm"
                      align="right"
                      ariaLabel={`Quy tắc cho ${exe}`}
                      className="w-52"
                      value={rule}
                      onChange={(nextRule) => setRuleForExe(exe, nextRule)}
                      options={RULE_OPTIONS}
                    />

                    {isExplicit && (
                      <button
                        type="button"
                        onClick={() => removeRuleForExe(exe)}
                        title="Đặt về mặc định"
                        aria-label={`Xoá quy tắc của ${exe}`}
                        className="flex h-7.5 w-7.5 items-center justify-center rounded-lg text-[var(--text-muted)] hover:bg-[var(--status-err-bg)] hover:text-[var(--status-err)] transition-colors cursor-pointer"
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
      </SurfaceCard>
    </div>
  );
}
