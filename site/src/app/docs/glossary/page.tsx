import type { Metadata } from "next";
import { DocPage } from "@/components/docs/DocPage";
import { Glossary } from "@/components/docs/Glossary";
import { GLOSSARY_PAGE } from "@/lib/docs";

export const metadata: Metadata = {
  title: "Glossary · Outrein docs",
  description: GLOSSARY_PAGE.description,
  alternates: { canonical: "/docs/glossary" },
};

export default function GlossaryPage() {
  return (
    <DocPage slug={GLOSSARY_PAGE.slug} title={GLOSSARY_PAGE.title} description={GLOSSARY_PAGE.description} toc={false} prose={false}>
      <Glossary />
    </DocPage>
  );
}
