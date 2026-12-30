import { Box, Typography } from "@mui/material";
import { Shot } from "./Shot";
import { Eyebrow } from "./Section";

const PROMISES = [
  {
    id: "private",
    eyebrow: "Private",
    title: "Runs on your Mac.",
    body: "Chats, files, memory, Listen and the models themselves stay here. Nothing from those tools is uploaded. Web search and remote servers stay off or on Ask until you choose otherwise.",
    shot: "welcome-chat",
    alt: "The first chat: Where should we pick up, and starters including Private by default.",
  },
  {
    id: "free",
    eyebrow: "Free",
    title: "Open source, no account.",
    body: "Outrein is MIT licensed and runs open-weight, open-source models. The source is on GitHub. Download the disk image or install with Homebrew. There is no Outrein cloud model and no sign-in. You bring a Mac and a model that fits.",
    shot: "home",
    alt: "Home: the living plate, Where should we pick up, assistants on the composer, and Listen to a call.",
  },
  {
    id: "smarter",
    eyebrow: "Gets smarter",
    title: "You decide what it keeps.",
    body: "The adaptive harness tunes settings from how a model did on this Mac. Each answer can show what the model saw. Dreaming reads the day overnight and proposes memory changes. Morning review is where you keep, edit or drop each one.",
    shot: "journal",
    alt: "Memory › Dreams after a night: Good morning, chats read, facts filed, and memory changes waiting for review.",
  },
] as const;

export function PromiseSections() {
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: { xs: 8, md: 12 } }}>
      {PROMISES.map((p, i) => (
        <Box
          key={p.id}
          id={p.id}
          component="article"
          sx={{
            display: "grid",
            gridTemplateColumns: { xs: "1fr", md: i % 2 ? "minmax(0, 1.45fr) minmax(0, 1fr)" : "minmax(0, 1fr) minmax(0, 1.45fr)" },
            gap: { xs: 3.5, md: 7 },
            alignItems: "center",
          }}
        >
          <Box sx={{ order: { md: i % 2 ? 2 : 1 } }}>
            <Eyebrow>{p.eyebrow}</Eyebrow>
            <Typography variant="h3" sx={{ fontSize: "clamp(26px, 3vw, 36px)", lineHeight: 1.15, mt: 1, textWrap: "balance" }}>
              {p.title}
            </Typography>
            <Typography sx={{ mt: 2, color: "var(--oh-label-2)", fontSize: 18, textWrap: "pretty" }}>{p.body}</Typography>
          </Box>
          <Box sx={{ order: { md: i % 2 ? 1 : 2 } }}>
            <Shot name={p.shot} alt={p.alt} />
          </Box>
        </Box>
      ))}
    </Box>
  );
}
