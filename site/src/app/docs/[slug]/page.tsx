import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { DocPage } from "@/components/docs/DocPage";
import { DOC_PAGES, docBySlug } from "@/lib/docs";

// One import per page, so each MDX file is compiled at build time.
const CONTENT: Record<string, () => Promise<{ default: React.ComponentType }>> = {
  "getting-started": () => import("@/content/docs/getting-started.mdx"),
  "model-servers": () => import("@/content/docs/model-servers.mdx"),
  "chat-and-agents": () => import("@/content/docs/chat-and-agents.mdx"),
  "approvals-and-safety": () => import("@/content/docs/approvals-and-safety.mdx"),
  "computer-use": () => import("@/content/docs/computer-use.mdx"),
  projects: () => import("@/content/docs/projects.mdx"),
  "model-lab": () => import("@/content/docs/model-lab.mdx"),
  discovery: () => import("@/content/docs/discovery.mdx"),
  "skills-and-plugins": () => import("@/content/docs/skills-and-plugins.mdx"),
  mcp: () => import("@/content/docs/mcp.mdx"),
  sleep: () => import("@/content/docs/sleep.mdx"),
  ratchet: () => import("@/content/docs/ratchet.mdx"),
  "menu-bar": () => import("@/content/docs/menu-bar.mdx"),
  "settings-and-privacy": () => import("@/content/docs/settings-and-privacy.mdx"),
  cli: () => import("@/content/docs/cli.mdx"),
};

export const dynamicParams = false;

export function generateStaticParams() {
  return DOC_PAGES.map((p) => ({ slug: p.slug }));
}

export async function generateMetadata({ params }: { params: Promise<{ slug: string }> }): Promise<Metadata> {
  const page = docBySlug((await params).slug);
  if (!page) return {};
  return {
    title: `${page.title} · Outrein docs`,
    description: page.description,
    alternates: { canonical: `/docs/${page.slug}` },
    openGraph: { title: `${page.title} · Outrein docs`, description: page.description },
  };
}

export default async function Page({ params }: { params: Promise<{ slug: string }> }) {
  const { slug } = await params;
  const page = docBySlug(slug);
  const load = CONTENT[slug];
  if (!page || !load) notFound();
  const { default: Content } = await load();
  return (
    <DocPage slug={page.slug} title={page.title} description={page.description}>
      <Content />
    </DocPage>
  );
}
