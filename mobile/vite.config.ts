import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
// @ts-expect-error type error without @types/node package
import process from "node:process";

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
// Tauri sets this when the app runs on a phone, which reaches this computer over the network.
const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  root: here("."),
  base: "./",
  publicDir: here("../public"),
  plugins: [react()],
  clearScreen: false,
  build: { outDir: here("dist"), emptyOutDir: true },
  server: {
    port: 1430,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1431 } : undefined,
    // The art, theme and styles are the Mac app's own.
    fs: { allow: [here("..")] },
    watch: { ignored: ["**/src-tauri/**"] },
  },
});
