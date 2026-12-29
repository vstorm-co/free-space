import { isTauri } from "@tauri-apps/api/core";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { App } from "./App";
import { tauriApi } from "./core/api";
import "./styles.css";

const root = document.getElementById("root");
if (!root) throw new Error("missing #root");

// In a plain browser there is no core, so development uses made-up data.
const api = import.meta.env.DEV && !isTauri() ? (await import("./demo")).demoApi() : tauriApi;

// The menu of the web view offers to reload the page, which would lose the scan.
if (!import.meta.env.DEV) window.addEventListener("contextmenu", (e) => e.preventDefault());

createRoot(root).render(
  <StrictMode>
    <App api={api} />
  </StrictMode>,
);
