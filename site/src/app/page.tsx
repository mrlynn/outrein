import { Box } from "@mui/material";
import { Nav } from "@/components/Nav";
import { Hero } from "@/components/Hero";
import { Section } from "@/components/Section";
import { Demo } from "@/components/Demo";
import { FeatureRows, MoreGrid } from "@/components/Features";
import { PromiseSections } from "@/components/Promises";
import { CompareTable } from "@/components/Compare";
import { Backends, Promises } from "@/components/LocalFirst";
import { Closing, Footer } from "@/components/Footer";
import { Shot } from "@/components/Shot";
import { NaturalistPlate } from "@/components/NaturalistPlate";
import { FieldGuide } from "@/components/FieldGuide";
import { QuillDivider } from "@/components/QuillDivider";

export default function Home() {
  return (
    <>
      <Nav />
      <Box component="main">
        <Hero />
        <Box sx={{ maxWidth: 1200, mx: "auto", px: { xs: 2.5, sm: 3 }, mt: { xs: -2, md: -4 } }}>
          <Shot name="home" alt="Outrein's home screen: the living plate, 'Where should we pick up?', assistants on the composer, and Listen to a call." priority />
        </Box>
        <QuillDivider />
        <NaturalistPlate />
        <QuillDivider />
        <FieldGuide />
        <QuillDivider />
        <Section id="promises" eyebrow="Three promises" title="Private. Free. Gets smarter." lede="A free Mac app for local models, for people who want the work to stay on this Mac, with no account, and with a harness that learns from how the model behaves here.">
          <PromiseSections />
        </Section>
        <QuillDivider />
        <Section id="demo" eyebrow="Demo" title="About two minutes with Outrein." lede="First run, Auto, a chat, what the model saw, Memory, Activity, recipes you can make and share, and Runs. Recorded in the app's preview build.">
          <Demo />
        </Section>
        <QuillDivider />
        <Section id="features" eyebrow="What it does" title="The work stays here, and the harness keeps learning." lede="From Auto picking a model on this Mac to overnight dreaming, every step is on this machine.">
          <FeatureRows />
        </Section>
        <QuillDivider />
        <Section eyebrow="And more" title="Built to grow with you.">
          <MoreGrid />
        </Section>
        <QuillDivider />
        <Section id="compare" eyebrow="A fair comparison" title="Outrein and cloud assistants." lede="ChatGPT and Claude are cloud services with free tiers and paid plans. Outrein is a Mac app for models that run here.">
          <CompareTable />
        </Section>
        <QuillDivider />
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
