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

function applyAiWindowTheme(theme: string) {
  const normalized = theme === "light" ? "light" : "dark";
  const root = document.documentElement;
  root.dataset.theme = normalized;
  root.classList.toggle("dark", normalized === "dark");
  root.classList.toggle("light", normalized === "light");
  try {
    window.localStorage.setItem("minkey-theme", normalized);
  } catch {
    // Ignore storage errors
  }
}

export function AiCommandBarWindow() {
  const [aiCfg, setAiCfg] = useState<AiAssistantConfig | null>(null);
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
        applyAiWindowTheme(snap.ui_theme);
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
        // Invalidate any in-flight AI response from a previous session!
        requestSeqRef.current += 1;
        void minkeyApi
          .getSnapshot()
          .then((snap) => {
            if (disposed) return;
            applyAiWindowTheme(snap.ui_theme);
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
      minkeyApi.onThemeChanged((theme) => {
        if (!disposed) {
          applyAiWindowTheme(theme);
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

      // Ensure any just-clicked provider switch has persisted to Rust before running!
      await pendingProviderSwitchRef.current;
      if (reqSeq !== requestSeqRef.current) return;

      // Web Companion Mode (Direct Google / ChatGPT login — zero API key!)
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

      // Direct Headless Mode (Gemini CLI, Codex CLI, API Key, or Local Ollama)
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
    <div className="relative flex h-screen w-screen flex-col overflow-hidden rounded-2xl border border-cyan-400/25 glass-shell text-slate-100 select-none">
      <div className="pointer-events-none absolute -top-20 left-1/3 h-40 w-56 rounded-full bg-indigo-500/25 blur-3xl" />

      {/* Draggable Glass Header with Quick Login-Mode Switcher */}
      <header
        data-tauri-drag-region
        className="relative z-10 flex h-11 shrink-0 items-center justify-between gap-2 border-b border-white/10 bg-black/25 px-3.5"
      >
        <div data-tauri-drag-region className="flex items-center gap-2 shrink-0">
          <MinKeyLogo
            size={24}
            variant="ai"
            className="drop-shadow-[0_0_10px_rgba(6,182,212,0.45)]"
          />
          <span className="text-xs font-semibold text-white">MinKey AI</span>
        </div>

        {/* Instant Provider Pills + Active API/Local Badge */}
        <div className="flex items-center gap-1 overflow-x-auto">
          {customApiBadge && (
            <span className="rounded-lg border border-indigo-400/45 bg-indigo-500/20 px-2 py-1 text-[10px] font-semibold text-indigo-200 shrink-0">
              {customApiBadge}
            </span>
          )}
          {QUICK_PROVIDERS.map((p) => {
            const active = activeProvider === p.id;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => void switchProvider(p.id)}
                className={`rounded-lg px-2 py-1 text-[10px] font-semibold transition-all cursor-pointer ${
                  active
                    ? "bg-cyan-400/20 text-cyan-200 border border-cyan-400/40"
                    : "text-slate-400 hover:bg-white/5 hover:text-slate-200 border border-transparent"
                }`}
              >
                {p.label}
              </button>
            );
          })}
        </div>

        <button
          type="button"
          onClick={() => void minkeyApi.dismissAiBar()}
          aria-label="Đóng thanh AI"
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded-lg text-slate-400 hover:bg-white/10 hover:text-white cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </header>

      {/* Main Content */}
      <div className="relative z-10 flex flex-1 flex-col gap-3 overflow-y-auto p-4 select-text">
        {/* Source Text Box */}
        <div>
          <label className="mb-1 flex items-center justify-between text-[10px] font-medium uppercase tracking-wider text-slate-400">
            <span>Văn bản nguồn (tự bắt vùng bôi đen)</span>
            <span className="font-mono text-slate-500">
              {inputText.length} ký tự
            </span>
          </label>
          <textarea
            rows={2}
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            placeholder="Bôi đen câu văn rồi nhấn Ctrl+Shift+Space, hoặc nhập trực tiếp vào đây..."
            className="w-full resize-none rounded-xl border border-white/12 bg-black/35 px-3 py-2 text-xs text-white placeholder-slate-500 focus:border-cyan-400/60 focus:outline-none"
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
            className="flex-1 rounded-xl border border-white/12 bg-white/[0.04] px-3 py-2 text-xs text-white placeholder-slate-400 focus:border-indigo-400 focus:outline-none"
          />
          <button
            type="button"
            disabled={loading || dispatchingWeb || !customPrompt.trim()}
            onClick={submitCustomPrompt}
            className="btn-cta-primary flex items-center gap-1.5 rounded-xl bg-gradient-to-r from-indigo-500 to-cyan-500 px-3.5 py-2 text-xs font-semibold text-white disabled:opacity-40 cursor-pointer"
          >
            <Send className="h-3.5 w-3.5" />
            <span>Gửi</span>
          </button>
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
                  className="group flex items-start justify-between gap-2 rounded-xl border border-white/[0.08] bg-white/[0.03] p-3 text-left transition-all hover:border-cyan-400/40 hover:bg-indigo-500/15 cursor-pointer"
                >
                  <div className="flex items-start gap-2.5 min-w-0">
                    <Icon className="mt-0.5 h-4 w-4 shrink-0 text-cyan-300" />
                    <div className="min-w-0">
                      <div className="text-xs font-semibold text-white">
                        {item.label}
                      </div>
                      <div className="mt-0.5 text-[10px] text-slate-400 leading-snug">
                        {item.desc}
                      </div>
                    </div>
                  </div>
                  <kbd className="kbd-cap shrink-0">{item.shortcut}</kbd>
                </button>
              );
            })}
          </div>
        )}

        {/* Web Companion Handoff Card */}
        {webDispatchedPrompt && (
          <div className="flex flex-1 flex-col gap-3 rounded-xl border border-cyan-400/35 bg-cyan-950/25 p-3.5">
            <div className="flex items-center justify-between">
              <span className="text-xs font-semibold text-cyan-200">
                {activeProvider === "chatgpt_web"
                  ? "✨ Đã mở ChatGPT Web kèm câu lệnh!"
                  : "✨ Đã mở Gemini Web & chép sẵn câu lệnh vào Clipboard!"}
              </span>
              <button
                type="button"
                onClick={() => void minkeyApi.focusWebAiWindow(activeProvider)}
                className="flex items-center gap-1 text-[11px] text-indigo-300 hover:text-cyan-200 cursor-pointer"
              >
                <ExternalLink className="h-3 w-3" />
                <span>Hiện cửa sổ Web</span>
              </button>
            </div>

            <p className="whitespace-pre-line text-[11px] text-slate-300 leading-relaxed">
              {activeProvider === "chatgpt_web"
                ? "1. Xem câu trả lời trong cửa sổ ChatGPT vừa mở và bấm nút Copy.\n2. Bấm nút bên dưới (hoặc nhấn Enter) để MinKey tự dán ngược vào đúng vị trí bạn đang gõ!"
                : "1. Trong cửa sổ Gemini vừa mở, nhấn Ctrl + V rồi Enter.\n2. Bấm Copy câu trả lời từ Gemini, sau đó bấm nút bên dưới để MinKey dán thẳng vào ứng dụng gốc!"}
            </p>

            <div className="mt-auto flex items-center justify-between gap-2 pt-2 border-t border-white/10">
              <button
                type="button"
                onClick={() => setWebDispatchedPrompt(null)}
                className="rounded-lg px-2.5 py-1 text-[11px] text-slate-400 hover:bg-white/5 hover:text-white cursor-pointer"
              >
                ← Chọn lệnh khác
              </button>

              <button
                type="button"
                onClick={() => void handleApply()}
                className="btn-cta-primary flex items-center gap-1.5 rounded-lg bg-gradient-to-r from-indigo-500 to-cyan-500 px-3.5 py-1.5 text-xs font-semibold text-white shadow-[0_0_16px_rgba(6,182,212,0.3)] cursor-pointer"
              >
                <ClipboardPaste className="h-3.5 w-3.5" />
                <span>Dán kết quả vừa Copy vào ứng dụng gốc (Enter)</span>
              </button>
            </div>
          </div>
        )}

        {/* Loading State */}
        {loading && (
          <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-xl border border-cyan-400/25 bg-indigo-950/25 py-8">
            <Loader2 className="h-6 w-6 animate-spin text-cyan-300" />
            <div className="text-xs font-medium text-cyan-200">
              Đang gọi {activeProvider} xử lý ngữ cảnh...
            </div>
          </div>
        )}

        {/* Error Banner */}
        {errorMsg && (
          <div className="rounded-xl border border-rose-400/35 bg-rose-500/15 px-3.5 py-2.5 text-xs text-rose-200 leading-relaxed">
            {errorMsg}
          </div>
        )}

        {/* Headless CLI / API Output Preview & Commit Bar */}
        {result && !loading && (
          <div className="flex flex-1 flex-col gap-2.5 rounded-xl border border-cyan-400/30 bg-black/35 p-3">
            <div className="flex items-center justify-between text-[10px] text-slate-400">
              <span className="font-semibold uppercase tracking-wider text-cyan-300">
                Kết quả AI ({result.model})
              </span>
              <span className="font-mono text-emerald-300">
                ⚡ {result.elapsed_ms} ms
              </span>
            </div>

            <div className="max-h-28 overflow-y-auto whitespace-pre-wrap text-xs text-white leading-relaxed">
              {result.output_text}
            </div>

            <div className="mt-auto flex items-center justify-between gap-2 pt-2 border-t border-white/10">
              <button
                type="button"
                onClick={() => setResult(null)}
                className="rounded-lg px-2.5 py-1 text-[11px] text-slate-400 hover:bg-white/5 hover:text-white cursor-pointer"
              >
                ← Chọn lệnh khác
              </button>

              <div className="flex items-center gap-2">
                <button
                  type="button"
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
                  className="flex items-center gap-1.5 rounded-lg border border-white/12 bg-white/[0.05] px-3 py-1.5 text-xs text-slate-200 hover:bg-white/10 cursor-pointer"
                >
                  {copied ? (
                    <Check className="h-3.5 w-3.5 text-emerald-400" />
                  ) : (
                    <ClipboardCopy className="h-3.5 w-3.5" />
                  )}
                  <span>{copied ? "Đã copy" : "Sao chép"}</span>
                </button>

                <button
                  type="button"
                  onClick={() => void handleApply()}
                  className="btn-cta-primary flex items-center gap-1.5 rounded-lg bg-gradient-to-r from-indigo-500 to-cyan-500 px-3.5 py-1.5 text-xs font-semibold text-white shadow-[0_0_16px_rgba(6,182,212,0.3)] cursor-pointer"
                >
                  <CornerDownLeft className="h-3.5 w-3.5" />
                  <span>
                    {targetHwnd !== 0
                      ? "Thay thế tại chỗ (Enter)"
                      : "Copy & Đóng"}
                  </span>
                </button>
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
