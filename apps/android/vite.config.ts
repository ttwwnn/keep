/// <reference types="vitest/config" />
import { defineConfig } from "vite";
import preact from "@preact/preset-vite";

// The page the app shows, built into dist/ and packed into the APK (tauri.conf.json: frontendDist).
export default defineConfig({
  plugins: [preact()],
  clearScreen: false,
  resolve: { preserveSymlinks: true },
  server: {
    port: 1421,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "es2022",
    sourcemap: false,
    // Loaded from the APK, not the network: xterm.js in one chunk is fine.
    chunkSizeWarningLimit: 1500,
  },
  test: {
    environment: "node",
    include: ["src/**/*.test.ts"],
    // The page's stylesheet as text, for the tests of its rules (rodape.test.ts): vitest gives other CSS empty.
    css: { include: [/estilo\.css/] },
  },
});
