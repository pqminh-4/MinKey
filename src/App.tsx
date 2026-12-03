import { useCallback, useEffect, useRef, useState } from "react";
import { minkeyApi } from "./api";
import { AppShell } from "./components/layout/AppShell";
import { CommandPalette } from "./components/layout/CommandPalette";
import { UpdateModal } from "./components/ui/UpdateModal";
import { AiAssistantPage } from "./pages/AiAssistantPage";
import { EngineSettingsPage } from "./pages/EngineSettingsPage";
import { OverviewPage } from "./pages/OverviewPage";
import { PerAppPage } from "./pages/PerAppPage";
import { SnippetsPage } from "./pages/SnippetsPage";
import { ToolkitProfilesPage } from "./pages/ToolkitProfilesPage";
import type {
  AiAssistantConfig,
  AppSnapshot,
  EngineConfig,
  InputMethod,
  NavTabId,
  PlatformSettings,
  SnippetEntry,
  SyllableBreakdown,
  UpdateInfo,
  UpdateProgressEvent,
} from "./types";

function applyDocumentTheme(theme: string) {
  const normalized = theme === "light" ? "light" : "dark";
  const root = document.documentElement;
  root.dataset.theme = normalized;
  root.classList.toggle("dark", normalized === "dark");
  root.classList.toggle("light", normalized === "light");
}

export function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [activeTab, setActiveTab] = useState<NavTabId>("overview");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [liveBreakdown, setLiveBreakdown] = useState<SyllableBreakdown | null>(
    null
  );
  const [liveWord, setLiveWord] = useState("");
  const [liveLatencyUs, setLiveLatencyUs] = useState(0);
  const [pendingUpdate, setPendingUpdate] = useState<UpdateInfo | null>(null);
  const [updateModalOpen, setUpdateModalOpen] = useState(false);
  const [updateProgress, setUpdateProgress] =
    useState<UpdateProgressEvent | null>(null);
  const fgRefreshTimerRef = useRef<number | null>(null);

  useEffect(() => {
    void minkeyApi.getSnapshot().then((snap) => {
      setSnapshot(snap);
      setLiveLatencyUs(snap.last_latency_us);
      setPendingUpdate(snap.pending_update);
      applyDocumentTheme(snap.ui_theme);
    });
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
          void minkeyApi.getSnapshot().then((snap) => {
            if (disposed) return;
            setSnapshot(snap);
            if (snap.pending_update) {
              setPendingUpdate(snap.pending_update);
              setUpdateModalOpen(true);
            }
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

  // Subscribe to real-time Win32 Hook & App Watcher events (StrictMode-safe cleanup!)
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
          if (
            ev.exe_name &&
            ev.exe_name !== "minkey-app.exe" &&
            ev.exe_name !== "minkey.exe"
          ) {
            // Debounce rapid Alt+Tab bursts to avoid flooding IPC with icon payloads
            if (fgRefreshTimerRef.current !== null) {
              window.clearTimeout(fgRefreshTimerRef.current);
            }
            fgRefreshTimerRef.current = window.setTimeout(() => {
              fgRefreshTimerRef.current = null;
              if (!disposed) {
                void minkeyApi.getSnapshot().then((snap) => {
                  if (!disposed) setSnapshot(snap);
                });
              }
            }, 300);
          }
        } else if (ev.type === "engine_state_updated") {
          // Keep high-frequency typing telemetry isolated from root `snapshot` so other tabs don't re-render!
          setLiveWord(ev.word_surface);
          setLiveBreakdown(ev.breakdown);
          if (ev.latency_us > 0) {
            setLiveLatencyUs(ev.latency_us);
          }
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
      if (fgRefreshTimerRef.current !== null) {
        window.clearTimeout(fgRefreshTimerRef.current);
        fgRefreshTimerRef.current = null;
      }
      if (unlisten) unlisten();
    };
  }, []);

  // Global Ctrl+K Command Palette shortcut inside the Dashboard
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((prev) => !prev);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const handleToggleVi = useCallback(async () => {
    if (!snapshot) return;
    const next = await minkeyApi.setVietnameseEnabled(
      !snapshot.engine.vietnamese_enabled
    );
    setSnapshot(next);
  }, [snapshot]);

  const handleToggleTheme = useCallback(async () => {
    if (!snapshot) return;
    const nextTheme = snapshot.ui_theme === "light" ? "dark" : "light";
    applyDocumentTheme(nextTheme);
    const next = await minkeyApi.setAppPreferences(
      snapshot.eco_ram_mode,
      nextTheme
    );
    setSnapshot(next);
  }, [snapshot]);

  const handleUpdateEngine = useCallback(async (cfg: EngineConfig) => {
    const next = await minkeyApi.updateEngineConfig(cfg);
    setSnapshot(next);
  }, []);

  const handleUpdatePlatform = useCallback(async (plat: PlatformSettings) => {
    const next = await minkeyApi.updatePlatformSettings(plat);
    setSnapshot(next);
  }, []);

  const handleUpdateAi = useCallback(async (ai: AiAssistantConfig) => {
    const next = await minkeyApi.updateAiSettings(ai);
    setSnapshot(next);
  }, []);

  const handleUpsertSnippet = useCallback(async (entry: SnippetEntry) => {
    const next = await minkeyApi.upsertSnippet(entry);
    setSnapshot(next);
  }, []);

  const handleDeleteSnippet = useCallback(async (trigger: string) => {
    const next = await minkeyApi.deleteSnippet(trigger);
    setSnapshot(next);
  }, []);

  const handleSwitchProfile = useCallback(async (id: string) => {
    const next = await minkeyApi.switchProfile(id);
    setSnapshot(next);
  }, []);

  const handleSelectMethod = useCallback(
    (method: InputMethod) => {
      if (!snapshot) return;
      void handleUpdateEngine({ ...snapshot.engine, input_method: method });
    },
    [snapshot, handleUpdateEngine]
  );

  const handleSkipUpdate = useCallback(async (version: string) => {
    const next = await minkeyApi.skipUpdateVersion(version);
    setSnapshot(next);
    setPendingUpdate(null);
    setUpdateModalOpen(false);
  }, []);

  if (!snapshot) {
    return (
      <div className="flex h-screen w-screen items-center justify-center glass-shell rounded-2xl">
        <div className="text-xs font-mono text-cyan-300 animate-pulse">
          Đang khởi tạo MinKey Engine...
        </div>
      </div>
    );
  }

  return (
    <>
      <AppShell
        snapshot={snapshot}
        liveLatencyUs={liveLatencyUs}
        pendingUpdate={pendingUpdate}
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        onOpenPalette={() => setPaletteOpen(true)}
        onOpenUpdateModal={() => {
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
            liveLatencyUs={liveLatencyUs}
            liveBreakdown={liveBreakdown}
            liveWord={liveWord}
            onToggleVi={() => void handleToggleVi()}
            onUpdateEngine={(c) => void handleUpdateEngine(c)}
          />
        )}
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
            onUpsertSnippet={(e) => void handleUpsertSnippet(e)}
            onDeleteSnippet={(t) => void handleDeleteSnippet(t)}
            onSnapshotReplaced={setSnapshot}
          />
        )}
        {activeTab === "ai" && (
          <AiAssistantPage
            ai={snapshot.ai}
            onUpdateAi={(a) => void handleUpdateAi(a)}
            onSnapshotUpdated={setSnapshot}
          />
        )}
        {activeTab === "toolkit" && (
          <ToolkitProfilesPage
            snapshot={snapshot}
            onSnapshotUpdated={setSnapshot}
            onUpdateFound={(info) => {
              setPendingUpdate(info);
              setUpdateProgress(null);
              setUpdateModalOpen(true);
            }}
          />
        )}
      </AppShell>

      <UpdateModal
        open={updateModalOpen}
        update={pendingUpdate}
        progress={updateProgress}
        onClose={() => setUpdateModalOpen(false)}
        onSkipVersion={(ver) => void handleSkipUpdate(ver)}
      />

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        snapshot={snapshot}
        onNavigate={setActiveTab}
        onToggleVietnamese={() => void handleToggleVi()}
        onToggleTheme={() => void handleToggleTheme()}
        onSelectMethod={handleSelectMethod}
        onQuit={() => minkeyApi.quitApp()}
      />
    </>
  );
}
