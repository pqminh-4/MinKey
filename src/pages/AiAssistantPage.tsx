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
  Button,
  InlineBanner,
  Keycap,
  PageHeader,
  SettingGroup,
  StatusPill,
  SurfaceCard,
  SwitchRow,
} from "../components/ui/Primitives";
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
    modelDefault: "default",
    desc: "Đăng nhập tài khoản Google 1 lần trong cửa sổ Companion. Dùng miễn phí hoặc gói Google AI Pro.",
  },
  {
    id: "chatgpt_web",
    title: "ChatGPT Web (Đăng nhập ChatGPT)",
    tag: "Không cần API Key",
    modelDefault: "default",
    desc: "Đăng nhập tài khoản ChatGPT (Free / Plus). Tự điền & gửi prompt qua đường dẫn chính thức.",
  },
  {
    id: "gemini_cli",
    title: "Gemini / Antigravity CLI (OAuth · Ngầm)",
    tag: "Thay thế 1-chạm",
    modelDefault: "default",
    desc: "Tự nhận diện Google Antigravity CLI (agy) — trả kết quả thẳng vào AI Bar.",
  },
  {
    id: "codex_cli",
    title: "Codex CLI (ChatGPT OAuth · Ngầm)",
    tag: "Thay thế 1-chạm",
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
    desc: "Tốc độ phản hồi cực nhanh bằng API Key riêng.",
  },
  {
    id: "openai",
    title: "OpenAI / OpenRouter API",
    modelDefault: "gpt-4o-mini",
    endpointDefault: "https://api.openai.com/v1",
    desc: "Tương thích OpenAI, OpenRouter và các proxy REST.",
  },
  {
    id: "ollama",
    title: "Local AI (Ollama / LM Studio)",
    modelDefault: "qwen2.5:7b",
    endpointDefault: "http://localhost:11434/v1",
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
    desc: "Tự nhận diện ngôn ngữ đoạn văn đang chọn và dịch tức thì ngay tại ô nhập liệu.",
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
      // Ignore transient error
    }
  };

  useEffect(() => {
    void refreshCliStatus();
  }, []);

  const isWebMode =
    ai.provider === "gemini_web" || ai.provider === "chatgpt_web";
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
    <div className="space-y-5">
      <PageHeader
        title="AI Inline Assistant"
        subtitle="Đăng nhập trực tiếp tài khoản Gemini / ChatGPT không cần API Key, hoặc kết nối CLI chính chủ / Local Ollama."
        rightSlot={
          <Button
            size="sm"
            variant="primary"
            onClick={() =>
              void minkeyApi
                .openAiCommandBar(
                  "hom nay chung ta ra mat bo go tieng viet MinKey the he moi cuc ky muot ma"
                )
                .catch((err) =>
                  setStatusBanner({ ok: false, text: String(err) })
                )
            }
          >
            <Play className="h-3.5 w-3.5" />
            <span>Mở thử AI Command Bar</span>
          </Button>
        }
      />

      {statusBanner && (
        <InlineBanner tone={statusBanner.ok ? "ok" : "err"}>
          {statusBanner.text}
        </InlineBanner>
      )}

      <SettingGroup>
        <SwitchRow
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
        />
      </SettingGroup>

      {/* Tier 1: Login-Based Providers */}
      <SurfaceCard className="space-y-3.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <LogIn
              className="h-4 w-4"
              style={{ color: "var(--accent-text)" }}
            />
            <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
              Đăng nhập tài khoản trực tiếp (Không cần API Key)
            </h2>
          </div>
          <StatusPill tone="accent">Khuyên dùng</StatusPill>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
          {LOGIN_PROVIDERS.map((p) => {
            const active = ai.provider === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => selectProvider(p.id, p.modelDefault)}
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
                    {p.title}
                  </span>
                  {active ? (
                    <Check
                      className="h-4 w-4 shrink-0"
                      style={{ color: "var(--accent-text)" }}
                    />
                  ) : (
                    <span className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-0.5 text-[10.5px] text-[var(--text-muted)] shrink-0">
                      {p.tag}
                    </span>
                  )}
                </div>
                <p className="mt-1 text-[11.5px] text-[var(--text-secondary)] leading-relaxed">
                  {p.desc}
                </p>
              </button>
            );
          })}
        </div>

        {/* Web Companion Setup */}
        {isWebMode && (
          <div className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-recessed)] p-4 flex flex-wrap items-center justify-between gap-3">
            <div className="min-w-0 flex-1">
              <div className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                {ai.provider === "chatgpt_web"
                  ? "Đăng nhập ChatGPT Web Companion"
                  : "Đăng nhập Google Gemini Web Companion"}
              </div>
              <p className="mt-1 text-[12px] text-[var(--text-secondary)] leading-relaxed">
                Phiên đăng nhập được lưu cục bộ trong WebView2. Sau khi đăng
                nhập xong, bạn có thể đóng cửa sổ đó lại và gọi{" "}
                <Keycap>Ctrl + Shift + Space</Keycap> bất cứ lúc nào.
              </p>
            </div>

            <Button
              size="sm"
              variant="primary"
              onClick={async () => {
                try {
                  await minkeyApi.openWebAiLogin(ai.provider);
                } catch (err) {
                  setStatusBanner({ ok: false, text: String(err) });
                }
              }}
            >
              <ExternalLink className="h-3.5 w-3.5" />
              <span>
                {ai.provider === "chatgpt_web"
                  ? "Mở & Đăng nhập ChatGPT"
                  : "Mở & Đăng nhập Gemini"}
              </span>
            </Button>
          </div>
        )}

        {/* CLI OAuth Setup */}
        {isCliMode && (
          <div className="rounded-xl border border-[var(--border-default)] bg-[var(--bg-recessed)] p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-[12.5px] font-semibold text-[var(--text-primary)]">
                <Terminal
                  className="h-4 w-4"
                  style={{ color: "var(--accent-text)" }}
                />
                <span>
                  {ai.provider === "gemini_cli"
                    ? "Google Gemini / Antigravity CLI (agy)"
                    : "OpenAI Codex CLI (@openai/codex)"}
                </span>
              </div>

              <div className="flex items-center gap-1.5">
                {cliInstalled ? (
                  <StatusPill tone="ok">
                    <ShieldCheck className="h-3 w-3" />
                    <span>Đã cài trên máy</span>
                  </StatusPill>
                ) : (
                  <StatusPill tone="warn">Chưa cài đặt</StatusPill>
                )}
                <Button
                  size="sm"
                  variant="ghost"
                  title="Kiểm tra lại trạng thái cài đặt CLI"
                  onClick={() => void refreshCliStatus()}
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                </Button>
              </div>
            </div>

            {cliPath && (
              <div className="font-mono text-[11px] text-[var(--text-muted)] truncate">
                Đường dẫn: {cliPath}
              </div>
            )}

            <p className="text-[12px] text-[var(--text-secondary)] leading-relaxed">
              Mở cửa sổ Terminal cài đặt tự động (nếu chưa có) và xác thực bằng
              tài khoản{" "}
              <strong>
                {ai.provider === "gemini_cli" ? "Google" : "ChatGPT Plus / Pro"}
              </strong>{" "}
              chính chủ. Sau khi đăng nhập xong, MinKey chạy ngầm và thay thế
              văn bản tại chỗ hoàn toàn tự động.
            </p>

            <div className="flex flex-wrap items-center gap-2">
              <Button
                size="sm"
                variant="primary"
                onClick={async () => {
                  try {
                    await minkeyApi.launchCliLogin(ai.provider);
                    setStatusBanner({
                      ok: true,
                      text: "Đã mở cửa sổ PowerShell đăng nhập. Sau khi đăng nhập xong trên trình duyệt, hãy bấm 'Kiểm tra kết nối CLI'!",
                    });
                  } catch (err) {
                    setStatusBanner({ ok: false, text: String(err) });
                  }
                }}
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
              </Button>

              <Button
                size="sm"
                variant="secondary"
                disabled={testing}
                onClick={() => void handleTestConnection()}
              >
                {testing ? (
                  <Loader2 className="h-3.5 w-3.5 mk-spinner" />
                ) : (
                  <Sparkles className="h-3.5 w-3.5" />
                )}
                <span>Kiểm tra kết nối CLI</span>
              </Button>
            </div>
          </div>
        )}
      </SurfaceCard>

      {/* Tier 2: API Key & Local Ollama */}
      <SurfaceCard className="space-y-3.5">
        <div className="flex items-center gap-2">
          <KeyRound
            className="h-4 w-4"
            style={{ color: "var(--accent-text)" }}
          />
          <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
            Tuỳ chọn nâng cao: API Key hoặc Local Ollama Offline
          </h2>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-2.5">
          {API_PROVIDERS.map((p) => {
            const active = ai.provider === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() =>
                  selectProvider(p.id, p.modelDefault, p.endpointDefault)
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
                    {p.title}
                  </span>
                  {active && (
                    <Check
                      className="h-4 w-4 shrink-0"
                      style={{ color: "var(--accent-text)" }}
                    />
                  )}
                </div>
                <p className="mt-1 text-[11.5px] text-[var(--text-secondary)] leading-relaxed">
                  {p.desc}
                </p>
              </button>
            );
          })}
        </div>

        {isApiOrLocal && (
          <div className="space-y-3 pt-1">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <div>
                <label className="block text-[11.5px] font-medium text-[var(--text-muted)] mb-1">
                  Tên mô hình (Model ID)
                </label>
                <div className="relative">
                  <Bot className="pointer-events-none absolute left-3 top-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
                  <input
                    type="text"
                    value={modelDraft}
                    onChange={(e) => {
                      const val = e.target.value;
                      setModelDraft(val);
                      scheduleAiFieldSave(val, endpointDraft);
                    }}
                    onBlur={() => void flushAiFieldSave()}
                    className="control-input h-9 w-full rounded-lg pl-9 pr-3 font-mono text-[12px]"
                  />
                </div>
              </div>

              <div>
                <label className="block text-[11.5px] font-medium text-[var(--text-muted)] mb-1">
                  Endpoint URL (Ollama / Custom HTTPS Proxy)
                </label>
                <div className="relative">
                  <Globe className="pointer-events-none absolute left-3 top-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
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
                    className="control-input h-9 w-full rounded-lg pl-9 pr-3 font-mono text-[12px]"
                  />
                </div>
              </div>
            </div>

            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-recessed)] p-3.5 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-[12.5px] font-semibold text-[var(--text-primary)]">
                  <Lock
                    className="h-4 w-4"
                    style={{ color: "var(--status-ok)" }}
                  />
                  <span>Windows Credential Manager Vault</span>
                </div>
                {ai.has_api_key && (
                  <StatusPill tone="ok">
                    <ShieldCheck className="h-3 w-3" />
                    <span>Đã lưu an toàn</span>
                  </StatusPill>
                )}
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <div className="relative flex-1 min-w-[200px]">
                  <KeyRound className="pointer-events-none absolute left-3 top-2.5 h-3.5 w-3.5 text-[var(--text-muted)]" />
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
                    className="control-input h-9 w-full rounded-lg pl-9 pr-3 font-mono text-[12px]"
                  />
                </div>
                <Button
                  size="sm"
                  variant="primary"
                  disabled={!apiKeyDraft.trim()}
                  onClick={() => void handleSaveKey()}
                >
                  Lưu vào Vault
                </Button>
                {ai.has_api_key && (
                  <Button
                    size="sm"
                    variant="danger"
                    title="Xoá API Key"
                    onClick={() => void handleDeleteKey()}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </Button>
                )}
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={testing}
                  onClick={() => void handleTestConnection()}
                >
                  {testing ? (
                    <Loader2 className="h-3.5 w-3.5 mk-spinner" />
                  ) : (
                    <Sparkles className="h-3.5 w-3.5" />
                  )}
                  <span>Kiểm tra kết nối</span>
                </Button>
              </div>
            </div>
          </div>
        )}
      </SurfaceCard>

      {/* Quick Actions Reference */}
      <SurfaceCard className="space-y-3">
        <div className="flex items-center gap-2">
          <Wand2
            className="h-4 w-4"
            style={{ color: "var(--accent-text)" }}
          />
          <h2 className="text-[13px] font-semibold text-[var(--text-primary)]">
            Phím tắt một chạm bên trong AI Command Bar
          </h2>
        </div>
        <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
          {BUILTIN_ACTIONS.map((act) => (
            <div
              key={act.title}
              className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-recessed)] p-3"
            >
              <div className="flex items-center justify-between gap-2">
                <div className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                  {act.title}
                </div>
                <Keycap>{act.key}</Keycap>
              </div>
              <p className="mt-1 text-[11.5px] text-[var(--text-secondary)] leading-relaxed">
                {act.desc}
              </p>
            </div>
          ))}
        </div>
      </SurfaceCard>
    </div>
  );
}
