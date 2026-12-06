import { Suspense, lazy, useCallback, useEffect, useRef, useState } from "react";
import { minkeyApi } from "./api";
import { AppShell } from "./components/layout/AppShell";
import { OverviewPage } from "./pages/OverviewPage";
import {
  pushLiveTelemetry,
  setInitialLatencyUs,
} from "./stores/liveTelemetry";
import type {
  AiAssistantConfig,
  AppSnapshot,
  EngineConfig,
  InputMethod,
  NavTabId,
  PlatformSettings,
  SnippetEntry,
  UpdateInfo,
  UpdateProgressEvent,
} from "./types";

// Code-split secondary tabs and modals so initial cold-start parses ONLY AppShell + OverviewPage!
const EngineSettingsPage = lazy(() =>
  import("./pages/EngineSettingsPage").then((m) => ({
    default: m.EngineSettingsPage,
  }))
);
const PerAppPage = lazy(() =>
  import("./pages/PerAppPage").then((m) => ({ default: m.PerAppPage }))
);
const SnippetsPage = lazy(() =>
  import("./pages/SnippetsPage").then((m) => ({ default: m.SnippetsPage }))
);
const AiAssistantPage = lazy(() =>
  import("./pages/AiAssistantPage").then((m) => ({
    default: m.AiAssistantPage,
  }))
);
const ToolkitProfilesPage = lazy(() =>
  import("./pages/ToolkitProfilesPage").then((m) => ({
    default: m.ToolkitProfilesPage,
  }))
);
const CommandPalette = lazy(() =>
  import("./components/layout/CommandPalette").then((m) => ({
    default: m.CommandPalette,
  }))
);
const UpdateModal = lazy(() =>
  import("./components/ui/UpdateModal").then((m) => ({
    default: m.UpdateModal,
  }))
);

function applyDocumentTheme(theme: string) {
  const normalized = theme === "light" ? "light" : "dark";
  const root = document.documentElement;
  root.dataset.theme = normalized;
  root.classList.toggle("dark", normalized === "dark");
  root.classList.toggle("light", normalized === "light");
  try {
    window.localStorage.setItem("minkey-theme", normalized);
  } catch {
    // Ignore storage quota / restriction errors
  }
}

function readBootstrapSnapshot(): AppSnapshot | null {
  if (typeof window === "undefined") return null;
  const boot = window.__MINKEY_BOOTSTRAP__;
  if (boot && typeof boot === "object" && boot.engine && boot.platform) {
    delete window.__MINKEY_BOOTSTRAP__;
    applyDocumentTheme(boot.ui_theme);
    setInitialLatencyUs(boot.last_latency_us);
    return boot;
  }
  return null;
}

function isSelfExeName(exeName: string): boolean {
  const lower = exeName.toLowerCase();
  return (
    lower === "minkey-app.exe" ||
    lower === "minkey.exe" ||
    (lower.startsWith("minkey_") && lower.endsWith("_portable.exe"))
  );
}

export function App() {
  const initialBootstrapRef = useRef<AppSnapshot | null | undefined>(undefined);
  if (initialBootstrapRef.current === undefined) {
    initialBootstrapRef.current = readBootstrapSnapshot();
  }
  const bootSnap = initialBootstrapRef.current;

  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(bootSnap);
  const [bootError, setBootError] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<NavTabId>("overview");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [pendingUpdate, setPendingUpdate] = useState<UpdateInfo | null>(
    bootSnap?.pending_update ?? null
  );
  const [updateModalOpen, setUpdateModalOpen] = useState(
    Boolean(bootSnap?.open_update_modal_requested && bootSnap?.pending_update)
  );
  const [updateProgress, setUpdateProgress] =
    useState<UpdateProgressEvent | null>(null);
  const snapshotSeqRef = useRef(0);
  const readySignaledRef = useRef(false);

  const commitSnapshot = useCallback((next: AppSnapshot) => {
    snapshotSeqRef.current += 1;
    setSnapshot(next);
  }, []);

  const signalDashboardReady = useCallback(() => {
    if (readySignaledRef.current) return;
    readySignaledRef.current = true;
    // Wait one browser animation frame so the painted DOM is committed to the WebView2 swapchain
    // BEFORE Rust reveals the window — guarantees ZERO blank/white Acrylic frame!
    window.requestAnimationFrame(() => {
      void minkeyApi.dashboardReady().catch(() => {});
    });
  }, []);

  const loadInitialSnapshot = useCallback(async () => {
    setBootError(null);
    try {
      const seq = ++snapshotSeqRef.current;
      const snap = await minkeyApi.getSnapshot();
      if (seq !== snapshotSeqRef.current) return;
      setSnapshot(snap);
      setInitialLatencyUs(snap.last_latency_us);
      setPendingUpdate(snap.pending_update);
      applyDocumentTheme(snap.ui_theme);
      if (snap.open_update_modal_requested && snap.pending_update) {
        setPaletteOpen(false);
        setUpdateProgress(null);
        setUpdateModalOpen(true);
      }
      signalDashboardReady();
    } catch (err) {
      setBootError(String(err));
      signalDashboardReady();
    }
  }, [signalDashboardReady]);

  useEffect(() => {
    if (bootSnap) {
      signalDashboardReady();
    } else {
      void loadInitialSnapshot();
    }
  }, [bootSnap, loadInitialSnapshot, signalDashboardReady]);

  // Refresh lightweight snapshot (<1ms, zero icon I/O) once whenever Dashboard wakes from Smart Suspend
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void minkeyApi
      .onDashboardShown(() => {
        if (disposed) return;
        const seq = ++snapshotSeqRef.current;
        void minkeyApi
          .getSnapshot()
          .then((snap) => {
            if (disposed || seq !== snapshotSeqRef.current) return;
            setSnapshot(snap);
            setPendingUpdate(snap.pending_update);
            applyDocumentTheme(snap.ui_theme);
            if (snap.open_update_modal_requested && snap.pending_update) {
              setPaletteOpen(false);
              setUpdateProgress(null);
              setUpdateModalOpen(true);
            }
          })
          .catch(() => {});
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      });

    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  // Listen to background Rust updater events (available update, Tray Balloon click, download progress)
  useEffect(() => {
    let disposed = false;
    const unlisteners: Array<() => void> = [];

    void Promise.all([
      minkeyApi.onUpdateAvailable((info) => {
        if (!disposed) {
          setPendingUpdate(info);
        }
      }),
      minkeyApi.onOpenUpdateModal(() => {
        if (!disposed) {
          const seq = ++snapshotSeqRef.current;
          void minkeyApi
            .getSnapshot()
            .then((snap) => {
              if (disposed || seq !== snapshotSeqRef.current) return;
              setSnapshot(snap);
              if (snap.pending_update) {
                setPendingUpdate(snap.pending_update);
                setPaletteOpen(false);
                setUpdateProgress(null);
                setUpdateModalOpen(true);
              }
            })
            .catch((err) => {
              if (!disposed) setErrorBanner(String(err));
            });
        }
      }),
      minkeyApi.onUpdateProgress((ev) => {
        if (!disposed) {
          setUpdateProgress(ev);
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
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  useEffect(() => {
    if (snapshot) {
      applyDocumentTheme(snapshot.ui_theme);
    }
  }, [snapshot?.ui_theme]);

  // Subscribe to real-time Win32 Hook & App Watcher events (only emitted by Rust while Dashboard is visible!)
  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void minkeyApi
      .onPlatformEvent((ev) => {
        if (disposed) return;

        if (ev.type === "mode_changed") {
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  engine: {
                    ...prev.engine,
                    vietnamese_enabled: ev.vietnamese_enabled,
                  },
                }
              : prev
          );
        } else if (ev.type === "tray_config_updated") {
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  engine: ev.engine,
                  platform: ev.platform,
                }
              : prev
          );
        } else if (ev.type === "foreground_app_changed") {
          // Zero-IPC in-place update of `recent_apps` (eliminates full `getSnapshot()` round-trips on Alt+Tab!)
          if (ev.exe_name && !isSelfExeName(ev.exe_name)) {
            const { type: _kind, ...appInfo } = ev;
            setSnapshot((prev) => {
              if (!prev) return prev;
              const lower = appInfo.exe_name.toLowerCase();
              const filtered = prev.recent_apps.filter(
                (a) => a.exe_name.toLowerCase() !== lower
              );
              return {
                ...prev,
                recent_apps: [appInfo, ...filtered].slice(0, 30),
              };
            });
          }
        } else if (ev.type === "engine_state_updated") {
          // Push keystroke telemetry into external store: ZERO root App/tab re-renders!
          pushLiveTelemetry(ev.word_surface, ev.breakdown, ev.latency_us);
        } else if (ev.type === "bypass_state_changed") {
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  bypass_reason: ev.bypassed ? ev.reason : null,
                }
              : prev
          );
        } else if (ev.type === "hook_recovered") {
          setSnapshot((prev) =>
            prev
              ? {
                  ...prev,
                  hook_reinstall_count: ev.reinstall_count,
                }
              : prev
          );
        } else if (ev.type === "hook_error") {
          setErrorBanner(
            `Cảnh báo Hook bàn phím: ${ev.message || "Không thể khởi chạy hook hệ thống."}`
          );
        } else if (ev.type === "update_notification_cleared") {
          setPendingUpdate(null);
        }
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      });

    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  }, []);

  // Global Ctrl+K Command Palette shortcut inside the Dashboard (blocked while UpdateModal is open!)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (updateModalOpen) return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [updateModalOpen]);

  const handleToggleVi = useCallback(async () => {
    if (!snapshot) return;
    try {
      const next = await minkeyApi.setVietnameseEnabled(
        !snapshot.engine.vietnamese_enabled
      );
      commitSnapshot(next);
    } catch (err) {
      setErrorBanner(String(err));
    }
  }, [commitSnapshot, snapshot]);

  const handleToggleTheme = useCallback(async () => {
    if (!snapshot) return;
    const prevTheme = snapshot.ui_theme;
    const nextTheme = prevTheme === "light" ? "dark" : "light";
    applyDocumentTheme(nextTheme);
    try {
      const next = await minkeyApi.setAppPreferences(
        snapshot.eco_ram_mode,
        nextTheme
      );
      commitSnapshot(next);
    } catch (err) {
      applyDocumentTheme(prevTheme);
      setErrorBanner(String(err));
    }
  }, [commitSnapshot, snapshot]);

  const handleUpdateEngine = useCallback(
    async (cfg: EngineConfig) => {
      try {
        const next = await minkeyApi.updateEngineConfig(cfg);
        commitSnapshot(next);
      } catch (err) {
        setErrorBanner(String(err));
      }
    },
    [commitSnapshot]
  );

  const handleUpdatePlatform = useCallback(
    async (plat: PlatformSettings) => {
      try {
        const next = await minkeyApi.updatePlatformSettings(plat);
        commitSnapshot(next);
      } catch (err) {
        setErrorBanner(String(err));
      }
    },
    [commitSnapshot]
  );

  const handleUpdateAi = useCallback(
    async (ai: AiAssistantConfig) => {
      try {
        const next = await minkeyApi.updateAiSettings(ai);
        commitSnapshot(next);
      } catch (err) {
        setErrorBanner(String(err));
        throw err;
      }
    },
    [commitSnapshot]
  );

  const handleUpsertSnippet = useCallback(
    async (entry: SnippetEntry) => {
      try {
        const next = await minkeyApi.upsertSnippet(entry);
        commitSnapshot(next);
      } catch (err) {
        setErrorBanner(String(err));
        throw err;
      }
    },
    [commitSnapshot]
  );

  const handleDeleteSnippet = useCallback(
    async (trigger: string) => {
      try {
        const next = await minkeyApi.deleteSnippet(trigger);
        commitSnapshot(next);
      } catch (err) {
        setErrorBanner(String(err));
        throw err;
      }
    },
    [commitSnapshot]
  );

  const handleSwitchProfile = useCallback(
    async (id: string) => {
      try {
        const next = await minkeyApi.switchProfile(id);
        commitSnapshot(next);
      } catch (err) {
        setErrorBanner(String(err));
      }
    },
    [commitSnapshot]
  );

  const handleSelectMethod = useCallback(
    (method: InputMethod) => {
      if (!snapshot) return;
      void handleUpdateEngine({ ...snapshot.engine, input_method: method });
    },
    [snapshot, handleUpdateEngine]
  );

  const handleReinstallHook = useCallback(async () => {
    try {
      const next = await minkeyApi.reinstallKeyboardHook();
      commitSnapshot(next);
    } catch (err) {
      setErrorBanner(String(err));
    }
  }, [commitSnapshot]);

  const handleSkipUpdate = useCallback(
    async (version: string) => {
      try {
        const next = await minkeyApi.skipUpdateVersion(version);
        commitSnapshot(next);
        setPendingUpdate(null);
        setUpdateModalOpen(false);
      } catch (err) {
        setErrorBanner(String(err));
      }
    },
    [commitSnapshot]
  );

  if (!snapshot) {
    return (
      <div className="flex h-screen w-screen flex-col items-center justify-center gap-3 glass-shell rounded-2xl p-6 text-center">
        {bootError ? (
          <>
            <div className="text-xs font-semibold text-rose-300">
              Không thể khởi tạo dữ liệu từ MinKey Engine
            </div>
            <div className="max-w-md text-[11px] text-slate-400">
              {bootError}
            </div>
            <button
              type="button"
              onClick={() => void loadInitialSnapshot()}
              className="btn-cta-primary rounded-xl bg-gradient-to-r from-indigo-500 to-cyan-500 px-4 py-1.5 text-xs font-semibold text-white cursor-pointer"
            >
              Thử lại
            </button>
          </>
        ) : (
          <div className="text-xs font-mono text-cyan-300 animate-pulse">
            Đang khởi tạo MinKey Engine...
          </div>
        )}
      </div>
    );
  }

  return (
    <>
      <AppShell
        snapshot={snapshot}
        pendingUpdate={pendingUpdate}
        activeTab={activeTab}
        errorBanner={errorBanner}
        onDismissError={() => setErrorBanner(null)}
        onSelectTab={setActiveTab}
        onOpenPalette={() => !updateModalOpen && setPaletteOpen(true)}
        onOpenUpdateModal={() => {
          setPaletteOpen(false);
          setUpdateProgress(null);
          setUpdateModalOpen(true);
        }}
        onToggleVi={() => void handleToggleVi()}
        onToggleTheme={() => void handleToggleTheme()}
        onSwitchProfile={(id) => void handleSwitchProfile(id)}
      >
        {activeTab === "overview" && (
          <OverviewPage
            snapshot={snapshot}
            onToggleVi={() => void handleToggleVi()}
            onUpdateEngine={(c) => void handleUpdateEngine(c)}
            onReinstallHook={() => void handleReinstallHook()}
          />
        )}
        <Suspense fallback={null}>
          {activeTab === "engine" && (
            <EngineSettingsPage
              engine={snapshot.engine}
              platform={snapshot.platform}
              onUpdateEngine={(c) => void handleUpdateEngine(c)}
              onUpdatePlatform={(p) => void handleUpdatePlatform(p)}
            />
          )}
          {activeTab === "per-app" && (
            <PerAppPage
              platform={snapshot.platform}
              recentApps={snapshot.recent_apps}
              appIcons={snapshot.app_icons}
              onUpdatePlatform={(p) => void handleUpdatePlatform(p)}
            />
          )}
          {activeTab === "snippets" && (
            <SnippetsPage
              engine={snapshot.engine}
              snippets={snapshot.snippets}
              onUpdateEngine={(c) => void handleUpdateEngine(c)}
              onUpsertSnippet={handleUpsertSnippet}
              onDeleteSnippet={handleDeleteSnippet}
              onSnapshotReplaced={commitSnapshot}
            />
          )}
          {activeTab === "ai" && (
            <AiAssistantPage
              ai={snapshot.ai}
              onUpdateAi={handleUpdateAi}
              onSnapshotUpdated={commitSnapshot}
            />
          )}
          {activeTab === "toolkit" && (
            <ToolkitProfilesPage
              snapshot={snapshot}
              onSnapshotUpdated={commitSnapshot}
              onUpdateFound={(info) => {
                setPendingUpdate(info);
                setPaletteOpen(false);
                setUpdateProgress(null);
                setUpdateModalOpen(true);
              }}
              onClearPendingUpdate={() => setPendingUpdate(null)}
            />
          )}
        </Suspense>
      </AppShell>

      {updateModalOpen && (
        <Suspense fallback={null}>
          <UpdateModal
            open={updateModalOpen}
            update={pendingUpdate}
            progress={updateProgress}
            onResetProgress={() => setUpdateProgress(null)}
            onClose={() => setUpdateModalOpen(false)}
            onSkipVersion={(ver) => void handleSkipUpdate(ver)}
          />
        </Suspense>
      )}

      {paletteOpen && !updateModalOpen && (
        <Suspense fallback={null}>
          <CommandPalette
            open={paletteOpen && !updateModalOpen}
            onClose={() => setPaletteOpen(false)}
            snapshot={snapshot}
            onNavigate={setActiveTab}
            onToggleVietnamese={() => void handleToggleVi()}
            onToggleTheme={() => void handleToggleTheme()}
            onSelectMethod={handleSelectMethod}
            onReinstallHook={() => void handleReinstallHook()}
            onQuit={() => minkeyApi.quitApp()}
          />
        </Suspense>
      )}
    </>
  );
}
