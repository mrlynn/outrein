import type { NextConfig } from "next";
import { fileURLToPath } from "node:url";

const config: NextConfig = {
  reactStrictMode: true,
  // The site is its own package inside the app's repository.
  turbopack: { root: fileURLToPath(new URL(".", import.meta.url)) },
  images: { unoptimized: true },
  agentRules: false,
  experimental: { agentUpgrade: false },
};

export default config;
