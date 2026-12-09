import { Suspense, lazy, useCallback, useEffect, useRef, useState } from "react";
import { minkeyApi } from "./api";
import { AppShell } from "./components/layout/AppShell";
import { Button } from "./components/ui/Primitives";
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
  PerformanceMode,
  PlatformSettings,
  SnippetEntry,
  UiAccent,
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
const SystemAppearancePage = lazy(() =>
  import("./pages/SystemAppearancePage").then((m) => ({
    default: m.SystemAppearancePage,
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

export function applyDocumentAppearance(
  theme: string,
  accent: string,
  effectivePerf: string
) {
  const normalizedTheme = theme === "light" ? "light" : "dark";
  const normalizedAccent =
    accent === "indigo" ||
    accent === "emerald" ||
    accent === "amber" ||
    accent === "rose"
      ? accent
      : "sapphire";
  const normalizedPerf = effectivePerf === "lite" ? "lite" : "quality";

  const root = document.documentElement;
  root.dataset.theme = normalizedTheme;
  root.dataset.accent = normalizedAccent;
  root.dataset.perf = normalizedPerf;
  root.classList.toggle("dark", normalizedTheme === "dark");
  root.classList.toggle("light", normalizedTheme === "light");

  try {
    window.localStorage.setItem("minkey-theme", normalizedTheme);
    window.localStorage.setItem("minkey-accent", normalizedAccent);
    window.localStorage.setItem("minkey-perf", normalizedPerf);
  } catch {
    // Ignore storage restriction errors
  }
}

function readBootstrapSnapshot(): AppSnapshot | null {
  if (typeof window === "undefined") return null;
  const boot = window.__MINKEY_BOOTSTRAP__;
  if (boot && typeof boot === "object" && boot.engine && boot.platform) {
    delete window.__MINKEY_BOOTSTRAP__;
    applyDocumentAppearance(
      boot.ui_theme,
      boot.ui_accent,
      boot.effective_performance_mode
    );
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
      applyDocumentAppearance(
        snap.ui_theme,
        snap.ui_accent,
        snap.effective_performance_mode
      );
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
            applyDocumentAppearance(
              snap.ui_theme,
              snap.ui_accent,
              snap.effective_performance_mode
            );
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
      applyDocumentAppearance(
        snapshot.ui_theme,
        snapshot.ui_accent,
        snapshot.effective_performance_mode
      );
    }
  }, [
    snapshot?.ui_theme,
    snapshot?.ui_accent,
    snapshot?.effective_performance_mode,
  ]);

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

  const handleUpdatePreferences = useCallback(
    async (patch: {
      eco_ram_mode?: boolean;
      ui_theme?: string;
      ui_accent?: UiAccent | string;
      performance_mode?: PerformanceMode | string;
    }) => {
      if (!snapshot) return;
      const prevTheme = snapshot.ui_theme;
      const prevAccent = snapshot.ui_accent;
      const prevEffPerf = snapshot.effective_performance_mode;

      const nextEco = patch.eco_ram_mode ?? snapshot.eco_ram_mode;
      const nextTheme = patch.ui_theme ?? snapshot.ui_theme;
      const nextAccent = patch.ui_accent ?? snapshot.ui_accent;
      const nextPerf = patch.performance_mode ?? snapshot.performance_mode;
      const optimisticEffPerf =
        nextPerf === "lite"
          ? "lite"
          : nextPerf === "quality"
            ? "quality"
            : snapshot.hardware_profile.recommended_mode === "lite"
              ? "lite"
              : "quality";

      applyDocumentAppearance(nextTheme, nextAccent, optimisticEffPerf);
      try {
        const next = await minkeyApi.setAppPreferences(
          nextEco,
          nextTheme,
          nextAccent,
          nextPerf
        );
        commitSnapshot(next);
      } catch (err) {
        applyDocumentAppearance(prevTheme, prevAccent, prevEffPerf);
        setErrorBanner(String(err));
      }
    },
    [commitSnapshot, snapshot]
  );

  const handleToggleTheme = useCallback(() => {
    if (!snapshot) return;
    void handleUpdatePreferences({
      ui_theme: snapshot.ui_theme === "light" ? "dark" : "light",
    });
  }, [handleUpdatePreferences, snapshot]);

  const handleChangePerformanceMode = useCallback(
    (mode: PerformanceMode) => {
      void handleUpdatePreferences({ performance_mode: mode });
    },
    [handleUpdatePreferences]
  );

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
      <div className="flex h-screen w-screen flex-col items-center justify-center gap-3 app-shell rounded-xl p-6 text-center">
        {bootError ? (
          <>
            <div
              className="text-[13px] font-semibold"
              style={{ color: "var(--status-err)" }}
            >
              Không thể khởi tạo dữ liệu từ MinKey Engine
            </div>
            <div className="max-w-md text-[12px] text-[var(--text-secondary)]">
              {bootError}
            </div>
            <Button
              variant="primary"
              size="sm"
              onClick={() => void loadInitialSnapshot()}
            >
              Thử lại
            </Button>
          </>
        ) : (
          <div
            className="text-[12.5px] font-mono"
            style={{ color: "var(--accent-text)" }}
          >
            Đang khởi tạo MinKey Engine...
          </div>
        )}
      </div>
    );
  }

  const isLite = snapshot.effective_performance_mode === "lite";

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
        onToggleTheme={handleToggleTheme}
        onChangePerformanceMode={handleChangePerformanceMode}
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
            />
          )}
          {activeTab === "settings" && (
            <SystemAppearancePage
              snapshot={snapshot}
              onUpdatePreferences={handleUpdatePreferences}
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
            lite={isLite}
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
            onToggleTheme={handleToggleTheme}
            onChangePerformanceMode={handleChangePerformanceMode}
            onSelectMethod={handleSelectMethod}
            onReinstallHook={() => void handleReinstallHook()}
            onQuit={() => minkeyApi.quitApp()}
          />
        </Suspense>
      )}
    </>
  );
}
