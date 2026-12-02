import { useCallback, useEffect, useState } from "react";
import { minkeyApi } from "./api";
import { AppShell } from "./components/layout/AppShell";
import { CommandPalette } from "./components/layout/CommandPalette";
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
} from "./types";

export function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [activeTab, setActiveTab] = useState<NavTabId>("overview");
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [liveBreakdown, setLiveBreakdown] = useState<SyllableBreakdown | null>(
    null
  );
  const [liveWord, setLiveWord] = useState("");

  useEffect(() => {
    void minkeyApi.getSnapshot().then(setSnapshot);
  }, []);

  // Subscribe to real-time Win32 Hook & App Watcher events
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void minkeyApi
      .onPlatformEvent((ev) => {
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
        } else if (ev.type === "foreground_app_changed") {
          if (
            ev.exe_name &&
            ev.exe_name !== "minkey-app.exe" &&
            ev.exe_name !== "minkey.exe"
          ) {
            void minkeyApi.getSnapshot().then(setSnapshot);
          }
        } else if (ev.type === "engine_state_updated") {
          setLiveWord(ev.word_surface);
          setLiveBreakdown(ev.breakdown);
          if (ev.latency_us > 0) {
            setSnapshot((prev) =>
              prev ? { ...prev, last_latency_us: ev.latency_us } : prev
            );
          }
        } else if (ev.type === "ai_assistant_hotkey") {
          setActiveTab("ai");
        }
      })
      .then((fn) => {
        unlisten = fn;
      });

    return () => {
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
        activeTab={activeTab}
        onSelectTab={setActiveTab}
        onOpenPalette={() => setPaletteOpen(true)}
        onToggleVi={() => void handleToggleVi()}
        onSwitchProfile={(id) => void handleSwitchProfile(id)}
      >
        {activeTab === "overview" && (
          <OverviewPage
            snapshot={snapshot}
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
          />
        )}
      </AppShell>

      <CommandPalette
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        snapshot={snapshot}
        onNavigate={setActiveTab}
        onToggleVietnamese={() => void handleToggleVi()}
        onSelectMethod={handleSelectMethod}
        onQuit={() => minkeyApi.quitApp()}
      />
    </>
  );
}
