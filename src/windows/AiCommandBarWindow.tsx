import { useCallback, useEffect, useRef, useState } from "react";
import {
  Check,
  ClipboardCopy,
  ClipboardPaste,
  CornerDownLeft,
  ExternalLink,
  Languages,
  Loader2,
  Send,
  Sparkles,
  Wand2,
  X,
  Zap,
} from "lucide-react";
import { minkeyApi } from "../api";
import { MinKeyLogo } from "../components/ui/MinKeyLogo";
import {
  Button,
  InlineBanner,
  Keycap,
  StatusPill,
} from "../components/ui/Primitives";
import type {
  AiAssistantConfig,
  AiExecutionResult,
  AiQuickAction,
} from "../types";

const QUICK_ACTIONS: Array<{
  shortcut: string;
  label: string;
  desc: string;
  action: AiQuickAction;
  icon: typeof Sparkles;
}> = [
  {
    shortcut: "1",
    label: "Thêm dấu & Sửa chính tả",
    desc: "Khôi phục dấu tiếng Việt tự nhiên theo ngữ cảnh",
    action: { kind: "restore_accents_and_fix" },
    icon: Sparkles,
  },
  {
    shortcut: "2",
    label: "Dịch nhanh Việt ↔ Anh",
    desc: "Tự nhận diện chiều dịch sang ngôn ngữ tự nhiên",
    action: { kind: "translate_bilingual" },
    icon: Languages,
  },
  {
    shortcut: "3",
    label: "Văn phong Chuyên nghiệp",
    desc: "Lịch sự, rõ ràng cho Email & công việc",
    action: { kind: "rewrite_professional" },
    icon: Wand2,
  },
  {
    shortcut: "4",
    label: "Viết gọn, Súc tích",
    desc: "Cắt gọn từ thừa, giữ trọn ý chính",
    action: { kind: "rewrite_concise" },
    icon: Zap,
  },
];

const QUICK_PROVIDERS = [
  { id: "gemini_web", label: "Gemini Web" },
  { id: "chatgpt_web", label: "ChatGPT Web" },
  { id: "gemini_cli", label: "Gemini (agy)" },
  { id: "codex_cli", label: "Codex CLI" },
];

const API_PROVIDER_LABELS: Record<string, string> = {
  gemini: "Gemini API",
  openai: "OpenAI API",
  ollama: "Local Ollama",
};

function applyAiWindowAppearance(
  theme: string,
  accent?: string,
  effectivePerf?: string
) {
  const normalizedTheme = theme === "light" ? "light" : "dark";
  const root = document.documentElement;
  root.dataset.theme = normalizedTheme;
  root.classList.toggle("dark", normalizedTheme === "dark");
  root.classList.toggle("light", normalizedTheme === "light");
  if (accent) {
    root.dataset.accent =
      accent === "indigo" ||
      accent === "emerald" ||
      accent === "amber" ||
      accent === "rose"
        ? accent
        : "sapphire";
  }
  if (effectivePerf) {
    root.dataset.perf = effectivePerf === "lite" ? "lite" : "quality";
  }
}

export function AiCommandBarWindow() {
  const [aiCfg, setAiCfg] = useState<AiAssistantConfig | null>(null);
  const [isLite, setIsLite] = useState(
    () => document.documentElement.dataset.perf === "lite"
  );
  const [inputText, setInputText] = useState("");
  const [targetHwnd, setTargetHwnd] = useState(0);
  const [customPrompt, setCustomPrompt] = useState("");
  const [loading, setLoading] = useState(false);
  const [dispatchingWeb, setDispatchingWeb] = useState(false);
  const [result, setResult] = useState<AiExecutionResult | null>(null);
  const [webDispatchedPrompt, setWebDispatchedPrompt] = useState<string | null>(
    null
  );
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);

  const requestSeqRef = useRef(0);
  const copiedTimerRef = useRef<number | null>(null);
  const dismissTimerRef = useRef<number | null>(null);
  const customInputRef = useRef<HTMLInputElement | null>(null);
  const pendingProviderSwitchRef = useRef<Promise<void>>(Promise.resolve());

  const clearPendingTimers = useCallback(() => {
    if (copiedTimerRef.current !== null) {
      window.clearTimeout(copiedTimerRef.current);
      copiedTimerRef.current = null;
    }
    if (dismissTimerRef.current !== null) {
      window.clearTimeout(dismissTimerRef.current);
      dismissTimerRef.current = null;
    }
  }, []);

  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    void Promise.all([minkeyApi.getSnapshot(), minkeyApi.getAiSession()])
      .then(([snap, sess]) => {
        if (disposed) return;
        applyAiWindowAppearance(
          snap.ui_theme,
          snap.ui_accent,
          snap.effective_performance_mode
        );
        setIsLite(snap.effective_performance_mode === "lite");
        setAiCfg(snap.ai);
        setTargetHwnd(sess.target_hwnd);
        if (sess.selected_text) setInputText(sess.selected_text);
      })
      .catch((err) => {
        if (!disposed) setErrorMsg(String(err));
      });

    void Promise.all([
      minkeyApi.onAiSession((sess) => {
        if (disposed) return;
        clearPendingTimers();
        requestSeqRef.current += 1;
        void minkeyApi
          .getSnapshot()
          .then((snap) => {
            if (disposed) return;
            applyAiWindowAppearance(
              snap.ui_theme,
              snap.ui_accent,
              snap.effective_performance_mode
            );
            setIsLite(snap.effective_performance_mode === "lite");
            setAiCfg(snap.ai);
          })
          .catch(() => {});
        setTargetHwnd(sess.target_hwnd);
        setInputText(sess.selected_text || "");
        setCustomPrompt("");
        setResult(null);
        setWebDispatchedPrompt(null);
        setErrorMsg(null);
        setCopied(false);
        setLoading(false);
        setDispatchingWeb(false);
      }),
      minkeyApi.onAppearanceChanged((payload) => {
        if (!disposed) {
          applyAiWindowAppearance(
            payload.ui_theme,
            payload.ui_accent,
            payload.effective_performance_mode
          );
          setIsLite(payload.effective_performance_mode === "lite");
        }
      }),
      minkeyApi.onThemeChanged((theme) => {
        if (!disposed) {
          applyAiWindowAppearance(theme);
        }
      }),
    ]).then((fns) => {
      if (disposed) {
        fns.forEach((fn) => fn());
      } else {
        unlisteners.push(...fns);
      }
    });

    return () => {
      disposed = true;
      clearPendingTimers();
      unlisteners.forEach((fn) => fn());
    };
  }, [clearPendingTimers]);

  const activeProvider = aiCfg?.provider ?? "gemini_web";
  const isWebCompanion =
    activeProvider === "gemini_web" || activeProvider === "chatgpt_web";
  const customApiBadge = API_PROVIDER_LABELS[activeProvider] ?? null;

  const switchProvider = async (nextProvider: string) => {
    if (!aiCfg) return;
    requestSeqRef.current += 1;
    setLoading(false);
    setDispatchingWeb(false);
    setResult(null);
    setWebDispatchedPrompt(null);
    setErrorMsg(null);

    const prevCfg = aiCfg;
    const updated: AiAssistantConfig = {
      ...aiCfg,
      provider: nextProvider,
      model:
        nextProvider === "gemini_cli" ||
        nextProvider === "codex_cli" ||
        nextProvider === "gemini_web" ||
        nextProvider === "chatgpt_web"
          ? "default"
          : aiCfg.model,
    };
    setAiCfg(updated);

    const promise = minkeyApi
      .updateAiSettings(updated)
      .then((snap) => {
        setAiCfg(snap.ai);
      })
      .catch((err) => {
        setAiCfg(prevCfg);
        setErrorMsg(String(err));
      });
    pendingProviderSwitchRef.current = promise;
    await promise;
  };

  const runAction = useCallback(
    async (action: AiQuickAction) => {
      if (loading || dispatchingWeb) return;
      if (!inputText.trim() && action.kind !== "custom") {
        setErrorMsg("Hãy bôi đen hoặc nhập nội dung cần xử lý trước nhé.");
        return;
      }

      setErrorMsg(null);
      const reqSeq = ++requestSeqRef.current;

      await pendingProviderSwitchRef.current;
      if (reqSeq !== requestSeqRef.current) return;

      if (isWebCompanion) {
        setDispatchingWeb(true);
        try {
          const prompt = await minkeyApi.dispatchWebAiAction(
            activeProvider,
            action,
            inputText
          );
          if (reqSeq === requestSeqRef.current) {
            setWebDispatchedPrompt(prompt);
          }
        } catch (err) {
          if (reqSeq === requestSeqRef.current) {
            setErrorMsg(String(err));
          }
        } finally {
          if (reqSeq === requestSeqRef.current) {
            setDispatchingWeb(false);
          }
        }
        return;
      }

      setLoading(true);
      setResult(null);
      try {
        const res = await minkeyApi.executeAiAction(action, inputText);
        if (reqSeq === requestSeqRef.current) {
          setResult(res);
        }
      } catch (err) {
        if (reqSeq === requestSeqRef.current) {
          setErrorMsg(String(err));
        }
      } finally {
        if (reqSeq === requestSeqRef.current) {
          setLoading(false);
        }
      }
    },
    [activeProvider, dispatchingWeb, inputText, isWebCompanion, loading]
  );

  const submitCustomPrompt = () => {
    const trimmed = customPrompt.trim();
    if (!trimmed || loading || dispatchingWeb) return;
    setCustomPrompt("");
    customInputRef.current?.blur();
    void runAction({ kind: "custom", instruction: trimmed });
  };

  const handleApply = useCallback(async () => {
    if (webDispatchedPrompt) {
      try {
        await minkeyApi.applyClipboardToTarget();
      } catch (err) {
        setErrorMsg(String(err));
      }
      return;
    }

    if (!result?.output_text) return;
    if (targetHwnd !== 0) {
      try {
        await minkeyApi.applyAiReplacement(result.output_text);
      } catch (err) {
        setErrorMsg(String(err));
      }
    } else {
      try {
        await navigator.clipboard.writeText(result.output_text);
        setCopied(true);
        clearPendingTimers();
        dismissTimerRef.current = window.setTimeout(() => {
          dismissTimerRef.current = null;
          setCopied(false);
          void minkeyApi.dismissAiBar();
        }, 650);
      } catch (err) {
        setErrorMsg(`Không thể sao chép kết quả: ${String(err)}`);
      }
    }
  }, [clearPendingTimers, result, targetHwnd, webDispatchedPrompt]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        void minkeyApi.dismissAiBar();
        return;
      }

      const tag = (e.target as HTMLElement | null)?.tagName;
      const inField = tag === "INPUT" || tag === "TEXTAREA";
      const onButton = tag === "BUTTON";

      if (
        (result || webDispatchedPrompt) &&
        e.key === "Enter" &&
        !e.shiftKey &&
        !inField &&
        !onButton
      ) {
        e.preventDefault();
        void handleApply();
        return;
      }

      if (!inField && !loading && !dispatchingWeb && !webDispatchedPrompt) {
        const match = QUICK_ACTIONS.find((q) => q.shortcut === e.key);
        if (match) {
          e.preventDefault();
          void runAction(match.action);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    dispatchingWeb,
    handleApply,
    loading,
    result,
    runAction,
    webDispatchedPrompt,
  ]);

  return (
    <div className="relative flex h-screen w-screen flex-col overflow-hidden rounded-xl app-shell select-none">
      {/* Spotlight Header */}
      <header
        data-tauri-drag-region
        className="flex h-11 shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] app-chrome px-3"
      >
        <div
          data-tauri-drag-region
          className="flex items-center gap-2 shrink-0"
        >
          <MinKeyLogo size={22} variant="ai" lite={isLite} />
          <span className="text-[13px] font-semibold text-[var(--text-primary)]">
            MinKey AI
          </span>
        </div>

        {/* Provider Segmented Strip */}
        <div className="flex items-center gap-1 overflow-x-auto">
          {customApiBadge && (
            <StatusPill tone="accent" className="shrink-0">
              {customApiBadge}
            </StatusPill>
          )}
          <div className="inline-flex items-center rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-recessed)] p-0.5">
            {QUICK_PROVIDERS.map((p) => {
              const active = activeProvider === p.id;
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => void switchProvider(p.id)}
                  className={`rounded-md px-2 py-0.5 text-[11px] font-medium transition-colors cursor-pointer whitespace-nowrap ${
                    active
                      ? "bg-[var(--bg-surface)] text-[var(--text-primary)] border border-[var(--border-default)] font-semibold"
                      : "border border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  {p.label}
                </button>
              );
            })}
          </div>
        </div>

        <button
          type="button"
          onClick={() => void minkeyApi.dismissAiBar()}
          aria-label="Đóng thanh AI"
          className="flex h-6.5 w-6.5 shrink-0 items-center justify-center rounded-md text-[var(--text-muted)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)] transition-colors cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </header>

      {/* Main Content */}
      <div className="flex flex-1 flex-col gap-3 overflow-y-auto p-4 select-text">
        {/* Source Text Box */}
        <div>
          <div className="mb-1 flex items-center justify-between text-[11px] font-medium text-[var(--text-muted)]">
            <span>Văn bản nguồn (tự bắt vùng bôi đen)</span>
            <span className="font-mono tabular-nums">
              {inputText.length} ký tự
            </span>
          </div>
          <textarea
            rows={2}
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            placeholder="Bôi đen câu văn rồi nhấn Ctrl+Shift+Space, hoặc nhập trực tiếp vào đây..."
            className="control-input w-full resize-none rounded-lg px-3 py-2 text-[12.5px] leading-relaxed"
          />
        </div>

        {/* Custom Instruction Bar */}
        <div className="flex items-center gap-2">
          <input
            ref={customInputRef}
            type="text"
            value={customPrompt}
            onChange={(e) => setCustomPrompt(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && customPrompt.trim()) {
                e.preventDefault();
                submitCustomPrompt();
              }
            }}
            placeholder="Hoặc gõ yêu cầu tuỳ chỉnh (vd: Dịch sang tiếng Nhật, viết thành 3 ý)..."
            className="control-input h-9 flex-1 rounded-lg px-3 text-[12.5px]"
          />
          <Button
            size="sm"
            variant="primary"
            className="h-9 px-3.5"
            disabled={loading || dispatchingWeb || !customPrompt.trim()}
            onClick={submitCustomPrompt}
          >
            <Send className="h-3.5 w-3.5" />
            <span>Gửi</span>
          </Button>
        </div>

        {/* 1-Tap Quick Action Grid */}
        {!result && !loading && !webDispatchedPrompt && (
          <div className="grid grid-cols-2 gap-2">
            {QUICK_ACTIONS.map((item) => {
              const Icon = item.icon;
              return (
                <button
                  key={item.shortcut}
                  type="button"
                  onClick={() => void runAction(item.action)}
                  className="surface-card flex items-start justify-between gap-2 rounded-xl p-3 text-left hover:border-[var(--accent-border)] hover:bg-[var(--bg-surface-hover)] transition-colors cursor-pointer"
                >
                  <div className="flex items-start gap-2.5 min-w-0">
                    <Icon
                      className="mt-0.5 h-4 w-4 shrink-0"
                      style={{ color: "var(--accent-text)" }}
                    />
                    <div className="min-w-0">
                      <div className="text-[12.5px] font-semibold text-[var(--text-primary)] leading-snug">
                        {item.label}
                      </div>
                      <div className="mt-0.5 text-[11px] text-[var(--text-secondary)] leading-snug">
                        {item.desc}
                      </div>
                    </div>
                  </div>
                  <Keycap className="shrink-0">{item.shortcut}</Keycap>
                </button>
              );
            })}
          </div>
        )}

        {/* Web Companion Handoff Card */}
        {webDispatchedPrompt && (
          <div className="surface-card flex flex-1 flex-col gap-3 rounded-xl p-3.5">
            <div className="flex items-center justify-between gap-2">
              <span
                className="text-[12.5px] font-semibold"
                style={{ color: "var(--accent-text)" }}
              >
                {activeProvider === "chatgpt_web"
                  ? "Đã mở ChatGPT Web kèm câu lệnh"
                  : "Đã mở Gemini Web & chép sẵn câu lệnh vào Clipboard"}
              </span>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void minkeyApi.focusWebAiWindow(activeProvider)}
              >
                <ExternalLink className="h-3.5 w-3.5" />
                <span>Hiện cửa sổ Web</span>
              </Button>
            </div>

            <p className="whitespace-pre-line text-[12px] text-[var(--text-secondary)] leading-relaxed">
              {activeProvider === "chatgpt_web"
                ? "1. Xem câu trả lời trong cửa sổ ChatGPT vừa mở và bấm nút Copy.\n2. Bấm nút bên dưới (hoặc nhấn Enter) để MinKey tự dán ngược vào đúng vị trí bạn đang gõ."
                : "1. Trong cửa sổ Gemini vừa mở, nhấn Ctrl + V rồi Enter.\n2. Bấm Copy câu trả lời từ Gemini, sau đó bấm nút bên dưới để MinKey dán thẳng vào ứng dụng gốc."}
            </p>

            <div className="mt-auto flex items-center justify-between gap-2 pt-2.5 border-t border-[var(--border-subtle)]">
              <Button
                size="sm"
                variant="ghost"
                onClick={() => setWebDispatchedPrompt(null)}
              >
                ← Chọn lệnh khác
              </Button>

              <Button
                size="sm"
                variant="primary"
                onClick={() => void handleApply()}
              >
                <ClipboardPaste className="h-3.5 w-3.5" />
                <span>Dán kết quả vừa Copy (Enter)</span>
              </Button>
            </div>
          </div>
        )}

        {/* Loading State */}
        {loading && (
          <div className="surface-card flex flex-1 flex-col items-center justify-center gap-2 rounded-xl py-8">
            <Loader2
              className="h-5 w-5 mk-spinner"
              style={{ color: "var(--accent-text)" }}
            />
            <div className="text-[12.5px] font-medium text-[var(--text-secondary)]">
              Đang gọi {activeProvider} xử lý ngữ cảnh...
            </div>
          </div>
        )}

        {/* Error Banner */}
        {errorMsg && <InlineBanner tone="err">{errorMsg}</InlineBanner>}

        {/* Headless CLI / API Output Preview */}
        {result && !loading && (
          <div className="surface-card flex flex-1 flex-col gap-2.5 rounded-xl p-3.5">
            <div className="flex items-center justify-between text-[11px]">
              <span
                className="font-semibold uppercase tracking-wider"
                style={{ color: "var(--accent-text)" }}
              >
                Kết quả AI ({result.model})
              </span>
              <span
                className="font-mono tabular-nums font-medium"
                style={{ color: "var(--status-ok)" }}
              >
                {result.elapsed_ms} ms
              </span>
            </div>

            <div className="max-h-28 overflow-y-auto whitespace-pre-wrap text-[12.5px] text-[var(--text-primary)] leading-relaxed">
              {result.output_text}
            </div>

            <div className="mt-auto flex items-center justify-between gap-2 pt-2.5 border-t border-[var(--border-subtle)]">
              <Button
                size="sm"
                variant="ghost"
                onClick={() => setResult(null)}
              >
                ← Chọn lệnh khác
              </Button>

              <div className="flex items-center gap-2">
                <Button
                  size="sm"
                  variant="secondary"
                  onClick={async () => {
                    try {
                      await navigator.clipboard.writeText(result.output_text);
                      setCopied(true);
                      if (copiedTimerRef.current !== null) {
                        window.clearTimeout(copiedTimerRef.current);
                      }
                      copiedTimerRef.current = window.setTimeout(() => {
                        copiedTimerRef.current = null;
                        setCopied(false);
                      }, 1500);
                    } catch (err) {
                      setErrorMsg(`Không thể sao chép: ${String(err)}`);
                    }
                  }}
                >
                  {copied ? (
                    <Check
                      className="h-3.5 w-3.5"
                      style={{ color: "var(--status-ok)" }}
                    />
                  ) : (
                    <ClipboardCopy className="h-3.5 w-3.5" />
                  )}
                  <span>{copied ? "Đã copy" : "Sao chép"}</span>
                </Button>

                <Button
                  size="sm"
                  variant="primary"
                  onClick={() => void handleApply()}
                >
                  <CornerDownLeft className="h-3.5 w-3.5" />
                  <span>
                    {targetHwnd !== 0
                      ? "Thay thế tại chỗ (Enter)"
                      : "Copy & Đóng"}
                  </span>
                </Button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
