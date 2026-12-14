import { defineConfig } from "vite";

export default defineConfig({
  // The IDE mock imports the crate sources as raw text, so the dev server
  // may read from the repo root.
  server: { port: 5173, open: false, fs: { allow: [".."] } },
  build: {
    target: "esnext",
    rollupOptions: { input: { main: "index.html", demo: "demo.html", ide: "ide.html" } },
  },
});
