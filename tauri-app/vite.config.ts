// SPDX-License-Identifier: GPL-3.0-or-later

import { resolve } from "path";

import tailwindcss from "@tailwindcss/vite";
import { tanstackRouter } from "@tanstack/router-plugin/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Ported from Nora's electron-vite renderer config: same aliases, same router
// code-splitting, so the copied components resolve without edits.
export default defineConfig({
  root: resolve(import.meta.dirname, "src/renderer"),
  build: {
    outDir: resolve(import.meta.dirname, "dist"),
    emptyOutDir: true,
    minify: true,
    sourcemap: true,
  },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  resolve: {
    alias: {
      "@renderer": resolve(import.meta.dirname, "src/renderer/src"),
      "@common": resolve(import.meta.dirname, "src/common"),
      "@assets": resolve(import.meta.dirname, "src/renderer/src/assets"),
      src: resolve(import.meta.dirname, "src"),
    },
  },
  plugins: [
    tanstackRouter({
      target: "react",
      routesDirectory: resolve(import.meta.dirname, "src/renderer/src/routes"),
      generatedRouteTree: resolve(
        import.meta.dirname,
        "src/renderer/src/routeTree.gen.ts",
      ),
      autoCodeSplitting: true,
    }),
    react(),
    tailwindcss(),
  ],
});
