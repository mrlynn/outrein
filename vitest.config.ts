import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    // Each worker sets up jsdom and reads our code once, and still gives every
    // test file its own window and modules. The default does both per file,
    // which took three times as long.
    pool: "vmThreads",
    include: ["src/**/*.test.ts", "src/**/*.test.tsx", "mobile/src/**/*.test.tsx", "scripts/**/*.test.mjs", "site/src/**/*.test.ts"],
    setupFiles: ["src/test/setup.ts"],
  },
});
