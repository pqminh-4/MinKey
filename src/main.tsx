import { StrictMode, Suspense, lazy } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./styles/app.css";

// Apply theme synchronously before first React paint to eliminate Dark->Light flash
// (prefer Rust-injected `__MINKEY_BOOTSTRAP__`, fallback to `localStorage`).
try {
  const bootstrapTheme = window.__MINKEY_BOOTSTRAP__?.ui_theme;
  const savedTheme =
    bootstrapTheme === "light" || bootstrapTheme === "dark"
      ? bootstrapTheme
      : window.localStorage.getItem("minkey-theme");
  if (savedTheme === "light" || savedTheme === "dark") {
    const root = document.documentElement;
    root.dataset.theme = savedTheme;
    root.classList.toggle("dark", savedTheme === "dark");
    root.classList.toggle("light", savedTheme === "light");
  }
} catch {
  // Storage may be unavailable in restricted webviews; backend snapshot will still sync theme.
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
