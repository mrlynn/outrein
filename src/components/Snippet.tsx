import { Box } from "@mui/material";

const START = "\u0002";
const END = "\u0003";

/** Splits a search snippet into plain text and matched words. */
export function snippetParts(snippet: string): { text: string; hit: boolean }[] {
  const out: { text: string; hit: boolean }[] = [];
  let rest = snippet;
  while (rest) {
    const s = rest.indexOf(START);
    if (s < 0) {
      out.push({ text: rest, hit: false });
      break;
    }
    if (s > 0) out.push({ text: rest.slice(0, s), hit: false });
    const e = rest.indexOf(END, s + 1);
    const end = e < 0 ? rest.length : e;
    out.push({ text: rest.slice(s + 1, end), hit: true });
    rest = e < 0 ? "" : rest.slice(e + 1);
  }
  return out.filter((p) => p.text);
}

/** A search snippet with the matched words marked. */
export function Snippet({ snippet, onAccent = false }: { snippet: string; onAccent?: boolean }) {
  return (
    <>
      {snippetParts(snippet).map((p, i) =>
        p.hit ? (
          <Box
            key={i}
            component="mark"
            sx={{
              bgcolor: onAccent ? "rgba(255,255,255,0.28)" : "color-mix(in srgb, var(--oh-yellow, #ffcc00) 45%, transparent)",
              color: "inherit",
              borderRadius: "3px",
              px: "1px",
            }}
          >
            {p.text}
          </Box>
        ) : (
          <span key={i}>{p.text}</span>
        ),
      )}
    </>
  );
}
