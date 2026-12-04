import { AlertTriangle, RotateCcw } from "lucide-react";
import {
  GlassCard,
  GlassToggle,
  SectionHeader,
} from "../components/ui/GlassPrimitives";
import type {
  CustomKeymap,
  EngineConfig,
  InjectionMode,
  InputMethod,
  PlatformSettings,
} from "../types";

const DEFAULT_CUSTOM_KEYMAP: CustomKeymap = {
  tone_sac: "s",
  tone_huyen: "f",
  tone_hoi: "r",
  tone_nga: "x",
  tone_nang: "j",
  remove_tone: "z",
  circumflex_a: "a",
  circumflex_e: "e",
  circumflex_o: "o",
  breve_a: "w",
  horn_ou: "w",
  stroke_d: "d",
};

function findCustomKeymapConflicts(km: CustomKeymap): Set<keyof CustomKeymap> {
  const conflicts = new Set<keyof CustomKeymap>();
  const byChar = new Map<string, Array<keyof CustomKeymap>>();
  for (const field of CUSTOM_FIELDS) {
    const ch = (km[field.key] || "").toLowerCase();
    if (!ch) continue;
    const list = byChar.get(ch) ?? [];
    list.push(field.key);
    byChar.set(ch, list);
  }
  for (const [, keys] of byChar) {
    if (keys.length <= 1) continue;
    // Allowed intentional multi-purpose pairs:
    // 1. `breve_a` + `horn_ou` (Telex `w` style)
    // 2. `circumflex_a` + `circumflex_e` + `circumflex_o` (VNI `6` / VIQR `^` style)
    const allBreveHorn = keys.every((k) => k === "breve_a" || k === "horn_ou");
    const allCircumflex = keys.every(
      (k) =>
        k === "circumflex_a" || k === "circumflex_e" || k === "circumflex_o"
    );
    if (!allBreveHorn && !allCircumflex) {
      keys.forEach((k) => conflicts.add(k));
    }
  }
  return conflicts;
}

interface EngineSettingsPageProps {
  engine: EngineConfig;
  platform: PlatformSettings;
  onUpdateEngine: (cfg: EngineConfig) => void;
  onUpdatePlatform: (plat: PlatformSettings) => void;
}

const METHOD_CARDS: Array<{
  id: InputMethod;
  title: string;
  desc: string;
  sample: string;
}> = [
  {
    id: "telex",
    title: "Telex Tiêu chuẩn",
    desc: "Tối ưu tốc độ với phím chữ cái & w -> ư thông minh.",
    sample: "tieengs vieetj -> tiếng việt",
  },
  {
    id: "simple_telex",
    title: "Simple Telex",
    desc: "Giữ phím w đơn lập thành chữ w, chỉ chuyển uw/ow/aw.",
    sample: "duwowcj -> được | w -> w",
  },
  {
    id: "vni",
    title: "Kiểu gõ VNI",
    desc: "Dùng dãy phím số 1..9 tách biệt hoàn toàn với chữ tiếng Anh.",
    sample: "tie61ng vie65t -> tiếng việt",
  },
  {
    id: "viqr",
    title: "Kiểu gõ VIQR",
    desc: "Quy ước dấu trực quan chuẩn RFC 1456.",
    sample: "tie^'ng vie^.t -> tiếng việt",
  },
  {
    id: "custom",
    title: "Tự định nghĩa (Custom)",
    desc: "Tuỳ biến từng phím thanh điệu và dấu mũ theo thói quen riêng.",
    sample: "Ánh xạ phím cá nhân hoá",
  },
];

const CUSTOM_FIELDS: Array<{ key: keyof CustomKeymap; label: string }> = [
  { key: "tone_sac", label: "Dấu Sắc (´)" },
  { key: "tone_huyen", label: "Dấu Huyền (`)" },
  { key: "tone_hoi", label: "Dấu Hỏi (?)" },
  { key: "tone_nga", label: "Dấu Ngã (~)" },
  { key: "tone_nang", label: "Dấu Nặng (.)" },
  { key: "remove_tone", label: "Xoá dấu thanh" },
  { key: "circumflex_a", label: "Mũ Â (â)" },
  { key: "circumflex_e", label: "Mũ Ê (ê)" },
  { key: "circumflex_o", label: "Mũ Ô (ô)" },
  { key: "breve_a", label: "Trăng Ă (ă)" },
  { key: "horn_ou", label: "Móc Ơ / Ư" },
  { key: "stroke_d", label: "Gạch ngang Đ (đ)" },
];

export function EngineSettingsPage({
  engine,
  platform,
  onUpdateEngine,
  onUpdatePlatform,
}: EngineSettingsPageProps) {
  const conflicts = findCustomKeymapConflicts(engine.custom_keymap);

  const updateKeymapChar = (field: keyof CustomKeymap, val: string) => {
    const chars = Array.from(val);
    const ch = chars[chars.length - 1];
    if (!ch) return;
    onUpdateEngine({
      ...engine,
      custom_keymap: {
        ...engine.custom_keymap,
        [field]: ch.toLowerCase(),
      },
    });
  };

  return (
    <div className="space-y-6">
      <SectionHeader
        title="Bộ gõ, Chính tả & Tương thích Hệ thống"
        subtitle="Tinh chỉnh phương pháp nhập liệu, quy tắc bỏ dấu tiếng Việt và thuật toán bảo toàn từ tiếng Anh."
      />

      {/* Input Method Selection Grid */}
      <GlassCard className="space-y-4">
        <h3 className="text-sm font-semibold text-white">Phương pháp gõ</h3>
        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
          {METHOD_CARDS.map((m) => {
            const active = engine.input_method === m.id;
            return (
              <button
                key={m.id}
                type="button"
                onClick={() => onUpdateEngine({ ...engine, input_method: m.id })}
                className={`flex flex-col justify-between rounded-xl border p-4 text-left transition-all cursor-pointer ${
                  active
                    ? "border-cyan-400/45 bg-gradient-to-br from-indigo-500/20 to-cyan-500/10 shadow-[0_0_20px_rgba(99,102,241,0.18)]"
                    : "border-white/[0.07] bg-white/[0.02] hover:border-white/20"
                }`}
              >
                <div>
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-semibold text-white">
                      {m.title}
                    </span>
                    {active && (
                      <span className="h-2 w-2 rounded-full bg-cyan-400 shadow-[0_0_8px_#22d3ee]" />
                    )}
                  </div>
                  <p className="mt-1.5 text-[11px] text-slate-400 leading-relaxed">
                    {m.desc}
                  </p>
                </div>
                <div className="mt-3 rounded-lg bg-black/30 px-2.5 py-1.5 font-mono text-[10px] text-cyan-300">
                  {m.sample}
                </div>
              </button>
            );
          })}
        </div>

        {/* Custom Keymap Matrix */}
        {engine.input_method === "custom" && (
          <div className="mt-4 rounded-xl border border-indigo-400/25 bg-indigo-950/20 p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="text-xs font-semibold text-indigo-200">
                Bảng ánh xạ phím tự định nghĩa (nhập 1 ký tự chữ, số hoặc ký hiệu)
              </div>
              <button
                type="button"
                onClick={() =>
                  onUpdateEngine({
                    ...engine,
                    custom_keymap: { ...DEFAULT_CUSTOM_KEYMAP },
                  })
                }
                className="flex items-center gap-1.5 rounded-lg border border-white/12 bg-white/[0.04] px-2.5 py-1 text-[11px] text-slate-300 hover:bg-white/10 hover:text-white transition-colors cursor-pointer"
              >
                <RotateCcw className="h-3 w-3" />
                <span>Khôi phục mặc định</span>
              </button>
            </div>

            {conflicts.size > 0 && (
              <div className="flex items-center gap-2 rounded-lg border border-amber-400/40 bg-amber-500/15 px-3 py-2 text-[11px] text-amber-200">
                <AlertTriangle className="h-3.5 w-3.5 shrink-0" />
                <span>
                  Phát hiện phím bị gán trùng chức năng! Các ô viền cam sẽ ưu tiên chức năng đầu tiên.
                </span>
              </div>
            )}

            <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-3">
              {CUSTOM_FIELDS.map((f) => {
                const isConflict = conflicts.has(f.key);
                return (
                  <div
                    key={f.key}
                    className={`flex items-center justify-between rounded-lg border px-3 py-2 ${
                      isConflict
                        ? "border-amber-400/60 bg-amber-500/10"
                        : "border-white/10 bg-black/30"
                    }`}
                  >
                    <span className="text-[11px] text-slate-300">{f.label}</span>
                    <input
                      type="text"
                      value={engine.custom_keymap[f.key]}
                      onChange={(e) => updateKeymapChar(f.key, e.target.value)}
                      className={`w-8 rounded py-0.5 text-center font-mono text-xs font-bold focus:outline-none focus:ring-1 ${
                        isConflict
                          ? "bg-amber-500/20 text-amber-200 focus:ring-amber-400"
                          : "bg-white/10 text-cyan-300 focus:ring-cyan-400"
                      }`}
                    />
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </GlassCard>

      {/* Tone Style Side-by-Side Comparison */}
      <GlassCard className="space-y-3">
        <h3 className="text-sm font-semibold text-white">
          Quy tắc vị trí đặt dấu thanh
        </h3>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          {[
            {
              id: "modern" as const,
              title: "Chuẩn Mới (Khuyến nghị)",
              examples: "hoà bình · thuỷ triều · mạnh khoẻ",
              sub: "Đặt dấu trên nguyên âm chính theo quy chuẩn Bộ GD&ĐT.",
            },
            {
              id: "traditional" as const,
              title: "Chuẩn Truyền Thống (Kiểu cũ)",
              examples: "hòa bình · thủy triều · mạnh khỏe",
              sub: "Đặt dấu ở âm đầu cho các vần mở oa, oe, uy.",
            },
          ].map((st) => {
            const active = engine.tone_style === st.id;
            return (
              <button
                key={st.id}
                type="button"
                onClick={() =>
                  onUpdateEngine({ ...engine, tone_style: st.id })
                }
                className={`rounded-xl border p-4 text-left transition-all cursor-pointer ${
                  active
                    ? "border-indigo-400/50 bg-indigo-500/15"
                    : "border-white/[0.07] bg-white/[0.02] hover:border-white/20"
                }`}
              >
                <div className="text-xs font-semibold text-white">
                  {st.title}
                </div>
                <div className="mt-2 font-mono text-xs text-cyan-300">
                  {st.examples}
                </div>
                <p className="mt-1.5 text-[11px] text-slate-400">{st.sub}</p>
              </button>
            );
          })}
        </div>
      </GlassCard>

      {/* Phonotactics, Smart English & Shorthands */}
      <GlassCard className="space-y-3">
        <h3 className="text-sm font-semibold text-white">
          Trí tuệ Ngôn ngữ & Gõ nhanh
        </h3>
        <div className="space-y-2.5">
          <GlassToggle
            checked={engine.spellcheck_enabled}
            onChange={(next) =>
              onUpdateEngine({ ...engine, spellcheck_enabled: next })
            }
            label="Kiểm tra chính tả âm vị Tiếng Việt (Phonotactics)"
            description="Ngăn bỏ dấu vào các tổ hợp phụ âm và nguyên âm không tồn tại trong tiếng Việt."
            badge="Core"
          />
          <GlassToggle
            checked={engine.smart_english_restore}
            onChange={(next) =>
              onUpdateEngine({
                ...engine,
                smart_english_restore: next,
                spellcheck_enabled: next ? true : engine.spellcheck_enabled,
              })
            }
            label="Tự động khôi phục từ Tiếng Anh & Lập trình"
            description={
              engine.spellcheck_enabled
                ? "Gõ song ngữ Việt – Anh mượt mà không cần tắt bộ gõ (window, raw, view, user, function, root, pass...)."
                : "Lưu ý: Tính năng này yêu cầu bật 'Kiểm tra chính tả âm vị' ở trên để tự nhận diện từ tiếng Anh."
            }
            badge="Smart"
          />
          <GlassToggle
            checked={engine.free_tone_marking}
            onChange={(next) =>
              onUpdateEngine({ ...engine, free_tone_marking: next })
            }
            label="Bỏ dấu tự do ở bất kỳ vị trí nào trong từ"
            description="Cho phép gõ dấu mũ hoặc dấu thanh ở cuối âm tiết (ví dụ: tienges -> tiếng)."
          />
          <GlassToggle
            checked={engine.telex_bracket_vowels}
            onChange={(next) =>
              onUpdateEngine({ ...engine, telex_bracket_vowels: next })
            }
            label="Gõ nhanh ngoặc vuông [ thành ơ và ] thành ư (Telex)"
            description="Nhấn đúp [[ hoặc ]] để xuất dấu ngoặc vuông gốc khi viết code."
          />
          <GlassToggle
            checked={engine.quick_start_consonants}
            onChange={(next) =>
              onUpdateEngine({ ...engine, quick_start_consonants: next })
            }
            label="Gõ tắt phụ âm đầu (cc=ch, gg=gi, kk=kh, nn=ng, qq=qu, pp=ph, tt=th)"
            description="Tăng tốc gõ văn bản dài cho người quen tốc ký."
          />
          <GlassToggle
            checked={engine.quick_end_consonants}
            onChange={(next) =>
              onUpdateEngine({ ...engine, quick_end_consonants: next })
            }
            label="Gõ tắt phụ âm cuối (g=ng, h=nh, k=ch)"
            description="Tự động mở rộng phụ âm cuối ngay sau nguyên âm."
          />
          <GlassToggle
            checked={engine.allow_foreign_consonants}
            onChange={(next) =>
              onUpdateEngine({ ...engine, allow_foreign_consonants: next })
            }
            label="Cho phép phụ âm đầu ngoại lai (f, j, w, z)"
            description="Bật nếu bạn thường xuyên viết từ mượn hoặc ngôn ngữ mạng có dấu tiếng Việt."
          />
        </div>
      </GlassCard>

      {/* System Injection & Hotkeys */}
      <GlassCard className="space-y-4">
        <h3 className="text-sm font-semibold text-white">
          Cơ chế Xuất phím & Phím tắt Toàn cục
        </h3>
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
          {[
            {
              id: "auto" as InjectionMode,
              label: "Tự động Thông minh",
              desc: "Chỉ bật khử gợi ý trên thanh địa chỉ/tìm kiếm trình duyệt (qua MSAA) & Excel; giữ SendInput Thuần siêu mượt cho Google Docs/Notion/Web.",
            },
            {
              id: "autocomplete_safe" as InjectionMode,
              label: "Luôn Khử Gợi Ý URL",
              desc: "Chống lặp chữ đầu từ tuyệt đối trên mọi ô nhập có gợi ý.",
            },
            {
              id: "fast_atomic" as InjectionMode,
              label: "SendInput Thuần",
              desc: "Độ trễ thấp nhất cho trình soạn thảo chuẩn.",
            },
          ].map((im) => {
            const active = platform.injection_mode === im.id;
            return (
              <button
                key={im.id}
                type="button"
                onClick={() =>
                  onUpdatePlatform({ ...platform, injection_mode: im.id })
                }
                className={`rounded-xl border p-3.5 text-left transition-all cursor-pointer ${
                  active
                    ? "border-cyan-400/45 bg-cyan-500/10 text-white"
                    : "border-white/[0.07] bg-white/[0.02] text-slate-300"
                }`}
              >
                <div className="text-xs font-semibold">{im.label}</div>
                <div className="mt-1 text-[11px] text-slate-400">{im.desc}</div>
              </button>
            );
          })}
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5 pt-1">
          <GlassToggle
            checked={platform.ctrl_shift_toggle}
            onChange={(next) =>
              onUpdatePlatform({ ...platform, ctrl_shift_toggle: next })
            }
            label="Chuyển Việt/Anh bằng Ctrl + Shift"
            description="Chỉ kích hoạt khi nhả phím, không ảnh hưởng phím tắt IDE."
          />
          <GlassToggle
            checked={platform.alt_z_toggle}
            onChange={(next) =>
              onUpdatePlatform({ ...platform, alt_z_toggle: next })
            }
            label="Chuyển Việt/Anh bằng Alt + Z"
            description="Phản hồi tức thì một chạm."
          />
        </div>
      </GlassCard>
    </div>
  );
}
