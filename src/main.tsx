import { StrictMode, Suspense, lazy } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./styles/app.css";

// Synchronously apply theme, accent & effective performance tier before first React paint
// so neither Dashboard nor AI Command Bar ever flashes wrong colors or glass/solid frames.
try {
  const boot = window.__MINKEY_BOOTSTRAP__;
  const bootApp = window.__MINKEY_APPEARANCE__;

  const savedTheme =
    boot?.ui_theme ??
    bootApp?.ui_theme ??
    window.localStorage.getItem("minkey-theme");
  const theme = savedTheme === "light" ? "light" : "dark";

  const savedAccent =
    boot?.ui_accent ??
    bootApp?.ui_accent ??
    window.localStorage.getItem("minkey-accent");
  const accent =
    savedAccent === "indigo" ||
    savedAccent === "emerald" ||
    savedAccent === "amber" ||
    savedAccent === "rose"
      ? savedAccent
      : "sapphire";

  const savedPerf =
    boot?.effective_performance_mode ??
    bootApp?.effective_performance_mode ??
    window.localStorage.getItem("minkey-perf");
  const perf = savedPerf === "lite" ? "lite" : "quality";

  const root = document.documentElement;
  root.dataset.theme = theme;
  root.dataset.accent = accent;
  root.dataset.perf = perf;
  root.classList.toggle("dark", theme === "dark");
  root.classList.toggle("light", theme === "light");
} catch {
  // Ignore storage restrictions; backend snapshot will synchronize immediately after mount.
}

function isAiCommandBarWindow(): boolean {
  const params = new URLSearchParams(window.location.search);
  if (params.get("window") === "ai-bar") {
    return true;
  }
  if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    try {
      return getCurrentWindow().label === "ai-bar";
    } catch {
      return false;
    }
  }
  return false;
}

const isAiBar = isAiCommandBarWindow();

const LazyDashboardApp = lazy(() =>
  import("./App").then((m) => ({ default: m.App }))
);
const LazyAiCommandBarWindow = lazy(() =>
  import("./windows/AiCommandBarWindow").then((m) => ({
    default: m.AiCommandBarWindow,
  }))
);

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Suspense fallback={null}>
      {isAiBar ? <LazyAiCommandBarWindow /> : <LazyDashboardApp />}
    </Suspense>
  </StrictMode>
);
