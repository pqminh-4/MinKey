import { useCallback, useEffect, useRef, useState } from "react";
import {
  Bot,
  Check,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  Lock,
  LogIn,
  Play,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Terminal,
  Trash2,
  Wand2,
} from "lucide-react";
import { minkeyApi } from "../api";
import {
  GlassCard,
  GlassToggle,
  SectionHeader,
} from "../components/ui/GlassPrimitives";
import type {
  AiAssistantConfig,
  AppSnapshot,
  CliLoginStatus,
} from "../types";

interface AiAssistantPageProps {
  ai: AiAssistantConfig;
  onUpdateAi: (ai: AiAssistantConfig) => Promise<void>;
  onSnapshotUpdated: (snap: AppSnapshot) => void;
}

const LOGIN_PROVIDERS = [
  {
    id: "gemini_web",
    title: "Gemini Web (Đăng nhập Google)",
    tag: "Không cần API Key",
    mode: "web" as const,
    modelDefault: "default",
    desc: "Đăng nhập tài khoản Google 1 lần trong cửa sổ nổi Companion. Dùng miễn phí hoặc gói Google AI Pro.",
  },
  {
    id: "chatgpt_web",
    title: "ChatGPT Web (Đăng nhập ChatGPT)",
    tag: "Không cần API Key",
    mode: "web" as const,
    modelDefault: "default",
    desc: "Đăng nhập tài khoản ChatGPT (Free / Plus). Tự động điền & gửi prompt qua đường dẫn chính thức.",
  },
  {
    id: "gemini_cli",
    title: "Gemini / Antigravity CLI (Google OAuth · Ngầm)",
    tag: "Thay thế tự động 1-chạm",
    mode: "cli" as const,
    modelDefault: "default",
    desc: "Tự nhận diện Google Antigravity CLI (agy) đăng nhập tài khoản Google — trả kết quả thẳng vào AI Bar.",
  },
  {
    id: "codex_cli",
    title: "Codex CLI (ChatGPT OAuth · Ngầm)",
    tag: "Thay thế tự động 1-chạm",
    mode: "cli" as const,
    modelDefault: "default",
    desc: "Dùng công cụ chính chủ @openai/codex đăng nhập ChatGPT Plus/Pro — chạy ngầm không cần mở Web.",
  },
];

const API_PROVIDERS = [
  {
    id: "gemini",
    title: "Google Gemini API",
    modelDefault: "gemini-2.5-flash",
    endpointDefault: "",
    needsKey: true,
    desc: "Tốc độ phản hồi cực nhanh bằng API Key riêng.",
  },
  {
    id: "openai",
    title: "OpenAI / OpenRouter API",
    modelDefault: "gpt-4o-mini",
    endpointDefault: "https://api.openai.com/v1",
    needsKey: true,
    desc: "Tương thích OpenAI, OpenRouter và các proxy chuẩn REST.",
  },
  {
    id: "ollama",
    title: "Local AI (Ollama / LM Studio)",
    modelDefault: "qwen2.5:7b",
    endpointDefault: "http://localhost:11434/v1",
    needsKey: false,
    desc: "Chạy 100% Offline trên máy, không cần mạng hay API Key.",
  },
];

const BUILTIN_ACTIONS = [
  {
    key: "1",
    title: "Thêm dấu & Sửa chính tả Ngữ cảnh",
    desc: 'Biến câu gõ vội không dấu ("hom nay hop luc 9h nhe") thành câu chuẩn xác hoàn chỉnh.',
  },
  {
    key: "2",
    title: "Dịch nhanh Song ngữ Việt ↔ Anh",
    desc: "Tự động nhận diện ngôn ngữ đoạn văn đang chọn và dịch tức thì ngay tại ô nhập liệu.",
  },
  {
    key: "3",
    title: "Nâng cấp Văn phong Chuyên nghiệp",
    desc: "Viết lại câu lịch sự, trang trọng cho Email công việc hoặc báo cáo khách hàng.",
  },
  {
    key: "4",
    title: "Viết gọn, Súc tích",
    desc: "Cắt gọn từ thừa, giữ trọn ý chính rõ ràng và dễ đọc ngay tại chỗ.",
  },
];

export function AiAssistantPage({
  ai,
  onUpdateAi,
  onSnapshotUpdated,
}: AiAssistantPageProps) {
  const [apiKeyDraft, setApiKeyDraft] = useState("");
  const [modelDraft, setModelDraft] = useState(ai.model);
  const [endpointDraft, setEndpointDraft] = useState(ai.endpoint_url);
  const [testing, setTesting] = useState(false);
  const [cliStatus, setCliStatus] = useState<CliLoginStatus | null>(null);
  const [statusBanner, setStatusBanner] = useState<{
    ok: boolean;
    text: string;
  } | null>(null);

  const debounceTimerRef = useRef<number | null>(null);
  const aiRef = useRef(ai);
  const modelDraftRef = useRef(modelDraft);
  const endpointDraftRef = useRef(endpointDraft);
  const dirtyRef = useRef(false);

  aiRef.current = ai;
  modelDraftRef.current = modelDraft;
  endpointDraftRef.current = endpointDraft;

  useEffect(() => {
    setModelDraft(ai.model);
    setEndpointDraft(ai.endpoint_url);
    dirtyRef.current = false;
  }, [ai.provider, ai.model, ai.endpoint_url]);

  const persistAi = useCallback(
    async (nextCfg: AiAssistantConfig) => {
      try {
        await onUpdateAi(nextCfg);
      } catch (err) {
        setStatusBanner({ ok: false, text: String(err) });
      }
    },
    [onUpdateAi]
  );

  const flushAiFieldSave = useCallback(async () => {
    if (debounceTimerRef.current !== null) {
      window.clearTimeout(debounceTimerRef.current);
      debounceTimerRef.current = null;
    }
    const latestAi = aiRef.current;
    const nextModel = modelDraftRef.current;
    const nextEndpoint = endpointDraftRef.current;
    if (
      dirtyRef.current &&
      (nextModel !== latestAi.model || nextEndpoint !== latestAi.endpoint_url)
    ) {
      dirtyRef.current = false;
      await persistAi({
        ...latestAi,
        model: nextModel,
        endpoint_url: nextEndpoint,
      });
    }
  }, [persistAi]);

  useEffect(() => {
    return () => {
      if (debounceTimerRef.current !== null) {
        window.clearTimeout(debounceTimerRef.current);
        debounceTimerRef.current = null;
      }
      if (dirtyRef.current) {
        const latestAi = aiRef.current;
        const nextModel = modelDraftRef.current;
        const nextEndpoint = endpointDraftRef.current;
        if (
          nextModel !== latestAi.model ||
          nextEndpoint !== latestAi.endpoint_url
        ) {
          dirtyRef.current = false;
          void onUpdateAi({
            ...latestAi,
            model: nextModel,
            endpoint_url: nextEndpoint,
          }).catch(() => {});
        }
      }
    };
  }, [onUpdateAi]);

  const scheduleAiFieldSave = (nextModel: string, nextEndpoint: string) => {
    dirtyRef.current = true;
    modelDraftRef.current = nextModel;
    endpointDraftRef.current = nextEndpoint;
    if (debounceTimerRef.current !== null) {
      window.clearTimeout(debounceTimerRef.current);
    }
    debounceTimerRef.current = window.setTimeout(() => {
      debounceTimerRef.current = null;
      void flushAiFieldSave();
    }, 400);
  };

  const selectProvider = (
    providerId: string,
    modelDefault: string,
    endpointDefault?: string
  ) => {
    if (debounceTimerRef.current !== null) {
      window.clearTimeout(debounceTimerRef.current);
      debounceTimerRef.current = null;
    }
    dirtyRef.current = false;
    setStatusBanner(null);
    setApiKeyDraft("");
    setModelDraft(modelDefault);
    const nextEndpoint = endpointDefault ?? aiRef.current.endpoint_url;
    setEndpointDraft(nextEndpoint);
    void persistAi({
      ...aiRef.current,
      provider: providerId,
      model: modelDefault,
      endpoint_url: nextEndpoint,
    });
  };

  const refreshCliStatus = async () => {
    try {
      const st = await minkeyApi.getCliLoginStatus();
      setCliStatus(st);
    } catch {
      // Ignore transient CLI detection error
    }
  };

  useEffect(() => {
    void refreshCliStatus();
  }, []);

  const isWebMode = ai.provider === "gemini_web" || ai.provider === "chatgpt_web";
  const isCliMode = ai.provider === "gemini_cli" || ai.provider === "codex_cli";
  const isApiOrLocal = !isWebMode && !isCliMode;

  const handleSaveKey = async () => {
    if (!apiKeyDraft.trim()) return;
    try {
      const snap = await minkeyApi.saveAiApiKey(ai.provider, apiKeyDraft);
      onSnapshotUpdated(snap);
      setApiKeyDraft("");
      setStatusBanner({
        ok: true,
        text: "Đã mã hoá và lưu API Key an toàn vào Windows Credential Manager!",
      });
    } catch (err) {
      setStatusBanner({ ok: false, text: String(err) });
    }
  };

  const handleDeleteKey = async () => {
    try {
      const snap = await minkeyApi.deleteAiApiKey(ai.provider);
      onSnapshotUpdated(snap);
      setStatusBanner({
        ok: true,
        text: "Đã xoá API Key khỏi Windows Credential Manager.",
      });
    } catch (err) {
      setStatusBanner({ ok: false, text: String(err) });
    }
  };

  const handleTestConnection = async () => {
    setTesting(true);
    setStatusBanner(null);
    try {
      await flushAiFieldSave();
      const res = await minkeyApi.testAiConnection();
      setStatusBanner({
        ok: true,
        text: `Kết nối thành công tới ${res.model}! Phản hồi: "${res.output_text}" (${res.elapsed_ms} ms).`,
      });
    } catch (err) {
      setStatusBanner({ ok: false, text: String(err) });
    } finally {
      setTesting(false);
    }
  };

  const cliInstalled =
    ai.provider === "gemini_cli"
      ? cliStatus?.gemini_cli_installed
      : cliStatus?.codex_cli_installed;
  const cliPath =
    ai.provider === "gemini_cli"
      ? cliStatus?.gemini_cli_path
      : cliStatus?.codex_cli_path;

  return (
    <div className="space-y-6">
      <SectionHeader
        title="AI Inline Assistant (Trợ lý Ngôn ngữ Tại chỗ)"
        subtitle="Đăng nhập trực tiếp tài khoản Gemini / ChatGPT không cần API Key, hoặc kết nối CLI chính chủ / Local Ollama."
        rightSlot={
          <button
            type="button"
            onClick={() =>
              void minkeyApi
                .openAiCommandBar(
                  "hom nay chung ta ra mat bo go tieng viet MinKey the he moi cuc ky muot ma"
                )
                .catch((err) =>
                  setStatusBanner({ ok: false, text: String(err) })
                )
            }
            className="btn-cta-primary flex items-center gap-1.5 rounded-xl bg-gradient-to-r from-indigo-500 to-cyan-500 px-3.5 py-1.5 text-xs font-semibold text-white shadow-[0_0_16px_rgba(6,182,212,0.3)] hover:opacity-95 cursor-pointer"
          >
            <Play className="h-3.5 w-3.5" />
            <span>Mở thử AI Command Bar</span>
          </button>
        }
      />

      {statusBanner && (
        <div
          className={`rounded-xl border px-4 py-2.5 text-xs font-medium leading-relaxed ${
            statusBanner.ok
              ? "border-emerald-400/35 bg-emerald-500/15 text-emerald-200"
              : "border-rose-400/35 bg-rose-500/15 text-rose-200"
          }`}
        >
          {statusBanner.text}
        </div>
      )}

      {/* Tier 1: Login-Based (Zero API Key) */}
      <GlassCard className="space-y-4">
        <GlassToggle
          checked={ai.enabled}
          onChange={(next) =>
            void persistAi({
              ...aiRef.current,
              model: modelDraftRef.current,
              endpoint_url: endpointDraftRef.current,
              enabled: next,
            })
          }
          label={`Kích hoạt Phím tắt AI Toàn cục (${ai.hotkey_label})`}
          description="Bôi đen bất kỳ đoạn văn bản nào và bấm Ctrl + Shift + Space để gọi trợ lý AI tức thì."
          badge="Live"
        />

        <div className="flex items-center justify-between pt-1">
          <div className="flex items-center gap-2">
            <LogIn className="h-4 w-4 text-cyan-400" />
            <h3 className="text-sm font-semibold text-white">
              Đăng nhập Tài khoản trực tiếp (Không cần API Key)
            </h3>
          </div>
          <span className="rounded-full bg-cyan-500/15 border border-cyan-400/30 px-2.5 py-0.5 text-[10px] font-semibold text-cyan-200">
            Khuyên dùng
          </span>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {LOGIN_PROVIDERS.map((p) => {
            const active = ai.provider === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => selectProvider(p.id, p.modelDefault)}
                className={`rounded-xl border p-4 text-left transition-all cursor-pointer ${
                  active
                    ? "border-cyan-400/50 bg-gradient-to-br from-indigo-500/20 to-cyan-500/12 shadow-[0_0_20px_rgba(6,182,212,0.14)]"
                    : "border-white/[0.08] bg-white/[0.02] hover:border-white/20"
                }`}
              >
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-semibold text-white">
                    {p.title}
                  </span>
                  {active ? (
                    <Check className="h-4 w-4 text-cyan-300 shrink-0" />
                  ) : (
                    <span className="rounded-md bg-white/[0.06] px-2 py-0.5 text-[10px] text-slate-300">
                      {p.tag}
                    </span>
                  )}
                </div>
                <p className="mt-1.5 text-[11px] text-slate-400 leading-relaxed">
                  {p.desc}
                </p>
              </button>
            );
          })}
        </div>

        {/* Contextual Action Panel for Web Companion Login */}
        {isWebMode && (
          <div className="rounded-xl border border-cyan-400/30 bg-cyan-950/20 p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <div className="text-xs font-semibold text-cyan-100">
                  {ai.provider === "chatgpt_web"
                    ? "Đăng nhập ChatGPT Web Companion"
                    : "Đăng nhập Google Gemini Web Companion"}
                </div>
                <p className="mt-1 text-[11px] text-slate-300 leading-relaxed">
                  Bấm nút bên cạnh để mở cửa sổ đăng nhập chính chủ (phiên đăng
                  nhập được lưu vĩnh viễn trong WebView2 của bạn). Sau khi đăng
                  nhập xong, bạn có thể đóng cửa sổ đó lại và dùng{" "}
                  <kbd className="kbd-cap">Ctrl + Shift + Space</kbd> bất cứ lúc
                  nào!
                </p>
              </div>

              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={async () => {
                    try {
                      await minkeyApi.openWebAiLogin(ai.provider);
                    } catch (err) {
                      setStatusBanner({ ok: false, text: String(err) });
                    }
                  }}
                  className="btn-cta-primary flex items-center gap-1.5 rounded-xl bg-gradient-to-r from-indigo-500 to-cyan-500 px-4 py-2 text-xs font-semibold text-white shadow-[0_0_16px_rgba(6,182,212,0.3)] hover:opacity-95 cursor-pointer"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                  <span>
                    {ai.provider === "chatgpt_web"
                      ? "Mở & Đăng nhập ChatGPT"
                      : "Mở & Đăng nhập Gemini"}
                  </span>
                </button>
              </div>
            </div>
          </div>
        )}

        {/* Contextual Action Panel for Official CLI OAuth Login */}
        {isCliMode && (
          <div className="rounded-xl border border-indigo-400/30 bg-indigo-950/25 p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-xs font-semibold text-white">
                <Terminal className="h-4 w-4 text-cyan-300" />
                <span>
                  {ai.provider === "gemini_cli"
                    ? "Google Gemini / Antigravity CLI (agy)"
                    : "OpenAI Codex CLI (@openai/codex)"}
                </span>
              </div>

              <div className="flex items-center gap-2">
                {cliInstalled ? (
                  <span className="flex items-center gap-1 rounded-full border border-emerald-400/35 bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-medium text-emerald-300">
                    <ShieldCheck className="h-3.5 w-3.5" />
                    <span>Đã cài sẵn trên máy</span>
                  </span>
                ) : (
                  <span className="rounded-full border border-amber-400/35 bg-amber-500/15 px-2.5 py-0.5 text-[11px] font-medium text-amber-200">
                    Chưa cài đặt
                  </span>
                )}
                <button
                  type="button"
                  onClick={() => void refreshCliStatus()}
                  title="Kiểm tra lại trạng thái cài đặt CLI"
                  className="rounded-lg p-1.5 text-slate-400 hover:bg-white/10 hover:text-white cursor-pointer"
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>

            {cliPath && (
              <div className="font-mono text-[10px] text-slate-400 truncate">
                Đường dẫn: {cliPath}
              </div>
            )}

            <p className="text-[11px] text-slate-300 leading-relaxed">
              Nhấn nút bên dưới để mở cửa sổ Terminal cài đặt tự động (nếu chưa
              có) và mở trình duyệt đăng nhập bằng tài khoản{" "}
              <strong>
                {ai.provider === "gemini_cli" ? "Google" : "ChatGPT Plus / Pro"}
              </strong>{" "}
              chính chủ. Sau khi đăng nhập xong, MinKey sẽ chạy ngầm và thay thế
              chữ tại chỗ hoàn toàn tự động!
            </p>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={async () => {
                  try {
                    await minkeyApi.launchCliLogin(ai.provider);
                    setStatusBanner({
                      ok: true,
                      text: "Đã mở cửa sổ PowerShell đăng nhập (Standard User). Sau khi đăng nhập xong trên trình duyệt, hãy bấm 'Kiểm tra kết nối'!",
                    });
                  } catch (err) {
                    setStatusBanner({ ok: false, text: String(err) });
                  }
                }}
                className="btn-cta-primary flex items-center gap-1.5 rounded-xl bg-gradient-to-r from-indigo-500 to-cyan-500 px-4 py-2 text-xs font-semibold text-white cursor-pointer"
              >
                <LogIn className="h-3.5 w-3.5" />
                <span>
                  {cliInstalled
                    ? ai.provider === "gemini_cli"
                      ? "Đăng nhập tài khoản Google (CLI)"
                      : "Đăng nhập tài khoản ChatGPT (CLI)"
                    : ai.provider === "gemini_cli"
                      ? "Cài đặt & Đăng nhập Google CLI"
                      : "Cài đặt & Đăng nhập ChatGPT CLI"}
                </span>
              </button>

              <button
                type="button"
                disabled={testing}
                onClick={() => void handleTestConnection()}
                className="flex items-center gap-1.5 rounded-xl border border-indigo-400/35 bg-indigo-500/20 px-3.5 py-2 text-xs font-semibold text-indigo-200 hover:bg-indigo-500/30 disabled:opacity-50 cursor-pointer"
              >
                {testing ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <Sparkles className="h-3.5 w-3.5" />
                )}
                <span>Kiểm tra kết nối CLI</span>
              </button>
            </div>
          </div>
        )}
      </GlassCard>

      {/* Tier 2: Advanced API Key & Local Ollama */}
      <GlassCard className="space-y-4">
        <div className="flex items-center gap-2">
          <KeyRound className="h-4 w-4 text-indigo-400" />
          <h3 className="text-sm font-semibold text-white">
            Tuỳ chọn Nâng cao: API Key hoặc Local Ollama Offline
          </h3>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
          {API_PROVIDERS.map((p) => {
            const active = ai.provider === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() =>
                  selectProvider(p.id, p.modelDefault, p.endpointDefault)
                }
                className={`rounded-xl border p-3.5 text-left transition-all cursor-pointer ${
                  active
                    ? "border-cyan-400/45 bg-gradient-to-br from-indigo-500/20 to-cyan-500/10"
                    : "border-white/[0.07] bg-white/[0.02] hover:border-white/20"
                }`}
              >
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-white">
                    {p.title}
                  </span>
                  {active && <Check className="h-4 w-4 text-cyan-300" />}
                </div>
                <p className="mt-1 text-[11px] text-slate-400 leading-relaxed">
                  {p.desc}
                </p>
              </button>
            );
          })}
        </div>

        {isApiOrLocal && (
          <>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-1">
              <div>
                <label className="block text-[11px] text-slate-400 mb-1">
                  Tên Mô hình (Model ID)
                </label>
                <div className="relative">
                  <Bot className="absolute left-3 top-2.5 h-3.5 w-3.5 text-slate-400" />
                  <input
                    type="text"
                    value={modelDraft}
                    onChange={(e) => {
                      const val = e.target.value;
                      setModelDraft(val);
                      scheduleAiFieldSave(val, endpointDraft);
                    }}
                    onBlur={() => void flushAiFieldSave()}
                    className="w-full rounded-xl border border-white/12 bg-black/35 pl-9 pr-3 py-2 font-mono text-xs text-white focus:border-cyan-400 focus:outline-none"
                  />
                </div>
              </div>

              <div>
                <label className="block text-[11px] text-slate-400 mb-1">
                  Endpoint URL (Ollama / Custom HTTPS Proxy)
                </label>
                <div className="relative">
                  <Globe className="absolute left-3 top-2.5 h-3.5 w-3.5 text-slate-400" />
                  <input
                    type="text"
                    value={endpointDraft}
                    onChange={(e) => {
                      const val = e.target.value;
                      setEndpointDraft(val);
                      scheduleAiFieldSave(modelDraft, val);
                    }}
                    onBlur={() => void flushAiFieldSave()}
                    placeholder="Để trống dùng Endpoint chính thức"
                    className="w-full rounded-xl border border-white/12 bg-black/35 pl-9 pr-3 py-2 font-mono text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
                  />
                </div>
              </div>
            </div>

            <div className="rounded-xl border border-white/10 bg-black/30 p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-xs font-semibold text-white">
                  <Lock className="h-4 w-4 text-emerald-400" />
                  <span>Kho lưu khoá bảo mật (Windows Credential Manager)</span>
                </div>
                {ai.has_api_key && (
                  <span className="flex items-center gap-1.5 rounded-full border border-emerald-400/35 bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-medium text-emerald-300">
                    <ShieldCheck className="h-3.5 w-3.5" />
                    <span>Đã lưu an toàn</span>
                  </span>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <div className="relative flex-1 min-w-[200px]">
                  <KeyRound className="absolute left-3 top-2.5 h-3.5 w-3.5 text-slate-400" />
                  <input
                    type="password"
                    value={apiKeyDraft}
                    onChange={(e) => setApiKeyDraft(e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && void handleSaveKey()}
                    placeholder={
                      ai.has_api_key
                        ? "Nhập khoá mới để thay thế..."
                        : "Dán API Key vào đây (không cần nếu dùng Ollama)..."
                    }
                    className="w-full rounded-xl border border-white/12 bg-black/40 pl-9 pr-3 py-2 font-mono text-xs text-white placeholder-slate-500 focus:border-cyan-400 focus:outline-none"
                  />
                </div>
                <button
                  type="button"
                  onClick={() => void handleSaveKey()}
                  disabled={!apiKeyDraft.trim()}
                  className="rounded-xl border border-cyan-400/35 bg-cyan-500/20 px-3.5 py-2 text-xs font-semibold text-cyan-200 hover:bg-cyan-500/30 disabled:opacity-40 cursor-pointer"
                >
                  Lưu vào Vault
                </button>
                {ai.has_api_key && (
                  <button
                    type="button"
                    onClick={() => void handleDeleteKey()}
                    title="Xoá API Key"
                    className="rounded-xl border border-rose-400/25 bg-rose-500/10 p-2 text-rose-300 hover:bg-rose-500/20 cursor-pointer"
                  >
                    <Trash2 className="h-4 w-4" />
                  </button>
                )}
                <button
                  type="button"
                  disabled={testing}
                  onClick={() => void handleTestConnection()}
                  className="flex items-center gap-1.5 rounded-xl border border-indigo-400/35 bg-indigo-500/20 px-3.5 py-2 text-xs font-semibold text-indigo-200 hover:bg-indigo-500/30 disabled:opacity-50 cursor-pointer"
                >
                  {testing ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <Sparkles className="h-3.5 w-3.5" />
                  )}
                  <span>Kiểm tra kết nối</span>
                </button>
              </div>
            </div>
          </>
        )}
      </GlassCard>

      {/* Builtin Quick Actions Preview */}
      <GlassCard className="space-y-3">
        <div className="flex items-center gap-2">
          <Wand2 className="h-4 w-4 text-indigo-400" />
          <h3 className="text-sm font-semibold text-white">
            Phím tắt Một-Chạm bên trong AI Command Bar
          </h3>
        </div>
        <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
          {BUILTIN_ACTIONS.map((act) => (
            <div
              key={act.title}
              className="rounded-xl border border-white/[0.07] bg-white/[0.02] p-3.5"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="text-xs font-semibold text-cyan-200">
                  {act.title}
                </div>
                <kbd className="kbd-cap">{act.key}</kbd>
              </div>
              <p className="mt-1.5 text-[11px] text-slate-400 leading-relaxed">
                {act.desc}
              </p>
            </div>
          ))}
        </div>
      </GlassCard>
    </div>
  );
}
