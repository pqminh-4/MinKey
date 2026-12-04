import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./styles/app.css";
import { App } from "./App";
import { AiCommandBarWindow } from "./windows/AiCommandBarWindow";

// Apply cached theme synchronously before first React paint to eliminate Dark->Light flash
// (CSP strictly forbids inline scripts in index.html).
try {
  const savedTheme = window.localStorage.getItem("minkey-theme");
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

createRoot(document.getElementById("root")!).render(
  <StrictMode>{isAiBar ? <AiCommandBarWindow /> : <App />}</StrictMode>
);
