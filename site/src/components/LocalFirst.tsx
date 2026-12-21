import { Box, Typography } from "@mui/material";

const BACKENDS = ["Built-in engine", "Ollama", "LM Studio", "MLX", "llama.cpp", "vLLM", "Any OpenAI-compatible server"];

const PROMISES: [string, string][] = [
  ["On this Mac", "Chats, memory, wikis, probes, cards and the leaderboard are kept in SQLite on your Mac. Nothing from them is uploaded."],
  ["Out only when you say", "Web search, remote MCP servers and fetching pages are off or on Ask until you choose otherwise, and each request shows as a step."],
  ["No cloud model needed", "Every feature runs on a model on your Mac, either from the built-in engine or a server you already run. Add an API key only if you want to point Outrein at a server of your own."],
];

export function Backends() {
  return (
    <Box sx={{ display: "flex", flexWrap: "wrap", justifyContent: "center", gap: 1 }} aria-label="Model servers Outrein works with">
      {BACKENDS.map((b) => (
        <Box key={b} component="span" sx={{ px: 1.75, py: 0.75, borderRadius: 999, border: "1px solid var(--oh-separator)", fontSize: 15, color: "var(--oh-label)", bgcolor: "var(--oh-elevated)" }}>
          {b}
        </Box>
      ))}
    </Box>
  );
}

export function Promises() {
  return (
    <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", md: "repeat(3, 1fr)" }, gap: { xs: 3, md: 5 }, mt: { xs: 5, md: 7 } }}>
      {PROMISES.map(([t, b]) => (
        <Box key={t} sx={{ borderTop: "2px solid var(--oh-engrave)", pt: 2 }}>
          <Typography component="h3" sx={{ fontWeight: 600, fontSize: 19 }}>
            {t}
          </Typography>
          <Typography sx={{ mt: 1, color: "var(--oh-label-2)", fontSize: 16 }}>{b}</Typography>
        </Box>
      ))}
    </Box>
  );
}
