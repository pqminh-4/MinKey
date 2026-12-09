import { AlertTriangle, Check, RotateCcw } from "lucide-react";
import {
  Button,
  InlineBanner,
  PageHeader,
  SettingGroup,
  SurfaceCard,
  SwitchRow,
} from "../components/ui/Primitives";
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
    desc: "Tối ưu tốc độ với phím chữ cái & w → ư thông minh.",
    sample: "tieengs vieetj → tiếng việt",
  },
  {
    id: "simple_telex",
    title: "Simple Telex",
    desc: "Giữ phím w đơn lập thành chữ w, chỉ chuyển uw/ow/aw.",
    sample: "duwowcj → được | w → w",
  },
  {
    id: "vni",
    title: "Kiểu gõ VNI",
    desc: "Dùng dãy phím số 1..9 tách biệt hoàn toàn với từ tiếng Anh.",
    sample: "tie61ng vie65t → tiếng việt",
  },
  {
    id: "viqr",
    title: "Kiểu gõ VIQR",
    desc: "Quy ước dấu trực quan chuẩn RFC 1456.",
    sample: "tie^'ng vie^.t → tiếng việt",
  },
  {
    id: "custom",
    title: "Tự định nghĩa (Custom)",
    desc: "Tuỳ biến từng phím thanh điệu và dấu mũ theo thói quen riêng.",
    sample: "Ánh xạ phím cá nhân hoá",
  },
];

const INJECTION_MODES: Array<{
  id: InjectionMode;
  label: string;
  desc: string;
}> = [
  {
    id: "auto",
    label: "Tự động Thông minh",
    desc: "Chỉ bật khử gợi ý trên thanh địa chỉ trình duyệt (MSAA) & Excel; giữ SendInput thuần siêu mượt cho Web/Docs/Notion.",
  },
  {
    id: "autocomplete_safe",
    label: "Luôn Khử Gợi Ý URL",
    desc: "Chống lặp chữ đầu từ tuyệt đối trên mọi ô nhập có autocomplete.",
  },
  {
    id: "fast_atomic",
    label: "SendInput Thuần",
    desc: "Độ trễ thấp nhất cho trình soạn thảo chuẩn & IDE.",
  },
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
    <div className="space-y-5">
      <PageHeader
        title="Bộ gõ, Chính tả & Tương thích Hệ thống"
        subtitle="Tinh chỉnh kiểu gõ, quy tắc bỏ dấu tiếng Việt, bảo toàn từ tiếng Anh và phím tắt toàn cục."
      />

      {/* Input Methods */}
      <SurfaceCard className="space-y-3.5">
        <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
          Phương pháp gõ
        </h2>

        <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-2.5">
          {METHOD_CARDS.map((m) => {
            const active = engine.input_method === m.id;
            return (
              <button
                key={m.id}
                type="button"
                onClick={() => onUpdateEngine({ ...engine, input_method: m.id })}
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
                    <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                      {m.title}
                    </span>
                    {active && (
                      <Check
                        className="h-4 w-4 shrink-0"
                        style={{ color: "var(--accent-text)" }}
                      />
                    )}
                  </div>
                  <p className="mt-1 text-[11.5px] text-[var(--text-secondary)] leading-relaxed">
                    {m.desc}
                  </p>
                </div>
                <div className="mt-2.5 rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-1 font-mono text-[10.5px] text-[var(--text-secondary)]">
                  {m.sample}
                </div>
              </button>
            );
          })}
        </div>

        {/* Custom Keymap Matrix */}
        {engine.input_method === "custom" && (
          <div className="mt-2 rounded-xl border border-[var(--border-default)] bg-[var(--bg-recessed)] p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                Bảng ánh xạ phím tự định nghĩa (nhập 1 ký tự chữ, số hoặc ký hiệu)
              </div>
              <Button
                size="sm"
                variant="secondary"
                onClick={() =>
                  onUpdateEngine({
                    ...engine,
                    custom_keymap: { ...DEFAULT_CUSTOM_KEYMAP },
                  })
                }
              >
                <RotateCcw className="h-3.5 w-3.5" />
                <span>Khôi phục mặc định</span>
              </Button>
            </div>

            {conflicts.size > 0 && (
              <InlineBanner tone="warn">
                <div className="flex items-center gap-2 text-[12px]">
                  <AlertTriangle className="h-4 w-4 shrink-0" />
                  <span>
                    Phát hiện phím bị gán trùng chức năng. Các ô viền cảnh báo sẽ
                    ưu tiên chức năng đầu tiên.
                  </span>
                </div>
              </InlineBanner>
            )}

            <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-2.5">
              {CUSTOM_FIELDS.map((f) => {
                const isConflict = conflicts.has(f.key);
                return (
                  <div
                    key={f.key}
                    className="flex items-center justify-between rounded-lg border px-3 py-2"
                    style={
                      isConflict
                        ? {
                            borderColor: "var(--status-warn-border)",
                            backgroundColor: "var(--status-warn-bg)",
                          }
                        : {
                            borderColor: "var(--border-subtle)",
                            backgroundColor: "var(--bg-surface)",
                          }
                    }
                  >
                    <span className="text-[11.5px] text-[var(--text-secondary)]">
                      {f.label}
                    </span>
                    <input
                      type="text"
                      value={engine.custom_keymap[f.key]}
                      onChange={(e) => updateKeymapChar(f.key, e.target.value)}
                      className="control-input h-7 w-8 rounded-md text-center font-mono text-[12px] font-bold"
                      style={{
                        color: isConflict
                          ? "var(--status-warn)"
                          : "var(--accent-text)",
                      }}
                    />
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </SurfaceCard>

      {/* Tone Style Comparison */}
      <SurfaceCard className="space-y-3">
        <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
          Quy tắc vị trí đặt dấu thanh
        </h2>
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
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
                className="rounded-xl border p-4 text-left transition-colors cursor-pointer"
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
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[13px] font-semibold text-[var(--text-primary)]">
                    {st.title}
                  </span>
                  {active && (
                    <Check
                      className="h-4 w-4 shrink-0"
                      style={{ color: "var(--accent-text)" }}
                    />
                  )}
                </div>
                <div
                  className="mt-2 font-mono text-[13px] font-semibold"
                  style={{ color: "var(--accent-text)" }}
                >
                  {st.examples}
                </div>
                <p className="mt-1 text-[11.5px] text-[var(--text-secondary)]">
                  {st.sub}
                </p>
              </button>
            );
          })}
        </div>
      </SurfaceCard>

      {/* Phonotactics & Shorthand Toggles (Clean Grouped Rows) */}
      <SettingGroup title="Trí tuệ ngôn ngữ & Gõ nhanh">
        <SwitchRow
          checked={engine.spellcheck_enabled}
          onChange={(next) =>
            onUpdateEngine({ ...engine, spellcheck_enabled: next })
          }
          label="Kiểm tra chính tả âm vị Tiếng Việt (Phonotactics)"
          description="Ngăn bỏ dấu vào các tổ hợp phụ âm và nguyên âm không tồn tại trong tiếng Việt."
        />
        <SwitchRow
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
              : "Tính năng này sẽ tự bật 'Kiểm tra chính tả âm vị' ở trên để nhận diện từ tiếng Anh."
          }
        />
        <SwitchRow
          checked={engine.free_tone_marking}
          onChange={(next) =>
            onUpdateEngine({ ...engine, free_tone_marking: next })
          }
          label="Bỏ dấu tự do ở bất kỳ vị trí nào trong từ"
          description="Cho phép gõ dấu mũ hoặc dấu thanh ở cuối âm tiết (ví dụ: tienges → tiếng)."
        />
        <SwitchRow
          checked={engine.telex_bracket_vowels}
          onChange={(next) =>
            onUpdateEngine({ ...engine, telex_bracket_vowels: next })
          }
          label="Gõ nhanh ngoặc vuông [ thành ơ và ] thành ư (Telex)"
          description="Nhấn đúp [[ hoặc ]] để xuất dấu ngoặc vuông gốc khi viết code."
        />
        <SwitchRow
          checked={engine.quick_start_consonants}
          onChange={(next) =>
            onUpdateEngine({ ...engine, quick_start_consonants: next })
          }
          label="Gõ tắt phụ âm đầu (cc=ch, gg=gi, kk=kh, nn=ng, qq=qu, pp=ph, tt=th)"
          description="Tăng tốc gõ văn bản dài cho người quen tốc ký."
        />
        <SwitchRow
          checked={engine.quick_end_consonants}
          onChange={(next) =>
            onUpdateEngine({ ...engine, quick_end_consonants: next })
          }
          label="Gõ tắt phụ âm cuối (g=ng, h=nh, k=ch)"
          description="Tự động mở rộng phụ âm cuối ngay sau nguyên âm."
        />
        <SwitchRow
          checked={engine.allow_foreign_consonants}
          onChange={(next) =>
            onUpdateEngine({ ...engine, allow_foreign_consonants: next })
          }
          label="Cho phép phụ âm đầu ngoại lai (f, j, w, z)"
          description="Bật nếu bạn thường viết từ mượn hoặc ngôn ngữ mạng có dấu tiếng Việt."
        />
      </SettingGroup>

      {/* Injection Mode */}
      <SurfaceCard className="space-y-3">
        <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
          Cơ chế xuất phím hệ thống
        </h2>
        <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
          {INJECTION_MODES.map((im) => {
            const active = platform.injection_mode === im.id;
            return (
              <button
                key={im.id}
                type="button"
                onClick={() =>
                  onUpdatePlatform({ ...platform, injection_mode: im.id })
                }
                className="rounded-xl border p-3.5 text-left transition-colors cursor-pointer"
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
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                    {im.label}
                  </span>
                  {active && (
                    <Check
                      className="h-3.5 w-3.5 shrink-0"
                      style={{ color: "var(--accent-text)" }}
                    />
                  )}
                </div>
                <p className="mt-1 text-[11.5px] text-[var(--text-secondary)] leading-relaxed">
                  {im.desc}
                </p>
              </button>
            );
          })}
        </div>
      </SurfaceCard>

      {/* Global Hotkeys */}
      <SettingGroup title="Phím tắt chuyển đổi nhanh Việt / Anh">
        <SwitchRow
          checked={platform.ctrl_shift_toggle}
          onChange={(next) =>
            onUpdatePlatform({ ...platform, ctrl_shift_toggle: next })
          }
          label="Chuyển Việt/Anh bằng Ctrl + Shift"
          description="Chỉ kích hoạt khi nhả phím, không ảnh hưởng các phím tắt tổ hợp trong IDE."
        />
        <SwitchRow
          checked={platform.alt_z_toggle}
          onChange={(next) =>
            onUpdatePlatform({ ...platform, alt_z_toggle: next })
          }
          label="Chuyển Việt/Anh bằng Alt + Z"
          description="Phản hồi tức thì một chạm."
        />
      </SettingGroup>
    </div>
  );
}
