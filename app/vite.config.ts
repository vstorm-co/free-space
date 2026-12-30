import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  // Tauri expects exactly this port.
  server: {
    port: 1430,
    strictPort: true,
    fs: { allow: [".", "../crates/rules/locales"] },
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: { target: "safari15" },
  test: { environment: "jsdom", testTimeout: 20_000 },
});
