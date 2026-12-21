import { Box } from "@mui/material";
import { Nav } from "@/components/Nav";
import { Hero } from "@/components/Hero";
import { Section } from "@/components/Section";
import { Demo } from "@/components/Demo";
import { FeatureRows, MoreGrid } from "@/components/Features";
import { Backends, Promises } from "@/components/LocalFirst";
import { Closing, Footer } from "@/components/Footer";
import { Shot } from "@/components/Shot";

export default function Home() {
  return (
    <>
      <Nav />
      <Box component="main">
        <Hero />
        <Box sx={{ maxWidth: 1200, mx: "auto", px: { xs: 2.5, sm: 3 }, mt: { xs: -2, md: -4 } }}>
          <Shot name="home" alt="Outrein's home screen: the living plate with a windmill, Pip, 'Where should we pick up?', the composer with qwen3:8b, and new open models." priority />
        </Box>
        <Section id="demo" eyebrow="Demo" title="A minute with Outrein." lede="From a question to a finished change, with every step on the record. Recorded in the app's preview build.">
          <Demo />
        </Section>
        <Section id="features" eyebrow="What it does" title="A whole agent, around a model on your Mac." lede="Outrein is the harness: the loop, the tools, the permissions, the memory and the instruments to see what your model is really doing.">
          <FeatureRows />
        </Section>
        <Section eyebrow="And more" title="Built to grow with you.">
          <MoreGrid />
        </Section>
        <Section id="local" eyebrow="Local first" title="Your models. Your Mac. Your data." lede="Outrein runs models itself with its built-in engine, so you don't need a server. If you already run one, it finds Ollama on its own and skips any server that isn't running.">
          <Backends />
          <Promises />
        </Section>
        <Closing />
      </Box>
      <Footer />
    </>
  );
}
