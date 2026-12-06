/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import preact from "@preact/preset-vite";

// The page Tauri shows. Port and settings are the ones Tauri's dev server
// expects (tauri.conf.json: devUrl).
export default defineConfig({
  plugins: [preact()],
  clearScreen: false,
  resolve: { preserveSymlinks: true },
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "es2022",
    sourcemap: false,
    // A desktop app loads its page from disk: xterm.js in one chunk is fine.
    chunkSizeWarningLimit: 1500,
  },
  test: {
    environment: "node",
    include: ["src/**/*.test.ts"],
  },
});
