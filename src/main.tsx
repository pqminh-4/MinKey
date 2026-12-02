import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import "./styles/app.css";
import { App } from "./App";
import { AiCommandBarWindow } from "./windows/AiCommandBarWindow";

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
