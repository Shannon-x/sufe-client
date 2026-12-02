import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { fileURLToPath, URL } from "node:url";

// Tauri exposes the platform via env vars at dev/build time.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig(async () => ({
  plugins: [vue()],

  // Interpret message ASTs instead of generating functions at runtime. Tauri's
  // production CSP disallows eval; our TypeScript locales still need a compiler.
  define: {
    __INTLIFY_JIT_COMPILATION__: true,
    __INTLIFY_DROP_MESSAGE_COMPILER__: false,
  },

  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
    },
  },

  // 1. Tauri uses Chromium/WebKit, not legacy browsers.
  // 2. Prevent vite from obscuring rust errors.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? { protocol: "ws", host, port: 1421 }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    target:
      process.env.TAURI_ENV_PLATFORM === "windows"
        ? "chrome105"
        : "safari14",
    rollupOptions: {
      output: {
        // These imports are plain, shared copy. Keep their content hash stable
        // across shell changes while both languages remain available offline.
        manualChunks: {
          "locale-messages": [
            "./src/i18n/zh-CN", "./src/i18n/en-US",
            "./src/i18n/client-zh", "./src/i18n/client-en",
            "./src/i18n/workspace", "./src/i18n/nodeViews",
          ],
        },
      },
    },
    minify: !process.env.TAURI_ENV_DEBUG ? "esbuild" : false,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
  },
}));
