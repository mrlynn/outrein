import { Nav } from "@/components/Nav";
import { Footer } from "@/components/Footer";
import { OutreinStory } from "@/art/OutreinStory";
import { SOURCE_URL } from "@/lib/links";

const title = "About Outrein · A letter from Michael Lynn";
const description = "Why Outrein is free and open source, who holds the reins of an AI agent, and what a little engraved bird has to do with it.";
export const metadata = {
  title, description, alternates: { canonical: "/about" },
  openGraph: { title, description, url: "/about", siteName: "Outrein", images: ["/og.png"] },
};

export default function About() {
  return <>
    <Nav />
    <main><OutreinStory source={SOURCE_URL} /></main>
    <Footer weatherCredit={false} />
  </>;
}
