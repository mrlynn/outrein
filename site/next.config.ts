import type { NextConfig } from "next";
import createMDX from "@next/mdx";
import { fileURLToPath } from "node:url";

const config: NextConfig = {
  reactStrictMode: true,
  // The docs are MDX files under src/content/docs.
  pageExtensions: ["ts", "tsx", "mdx"],
  // The site is its own package inside the app's repository.
  turbopack: { root: fileURLToPath(new URL(".", import.meta.url)) },
  images: { unoptimized: true },
  agentRules: false,
  experimental: { agentUpgrade: false },
};

// Plugins are named by string so Turbopack can load them.
const withMDX = createMDX({
  options: {
    remarkPlugins: ["remark-gfm"],
    rehypePlugins: ["rehype-slug"],
  },
});

export default withMDX(config);
