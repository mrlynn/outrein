import { Box } from "@mui/material";
import { Pip } from "../art/pip/Pip";

/** Where you are in the first run: Pip walks a short trail, one stop per step. */
export function Trail({ stops, at, working }: { stops: string[]; at: number; working?: boolean }) {
  const pos = (i: number) => `${(i / (stops.length - 1)) * 100}%`;
  return (
    <Box
      role="img"
      aria-label={`Step ${at + 1} of ${stops.length}: ${stops[at]}`}
      sx={{ position: "relative", width: { xs: 180, md: 260 }, height: 44, flexShrink: 0, mx: 2 }}
    >
      <Box sx={{ position: "absolute", left: 0, right: 0, bottom: 7, height: 0, borderTop: "1.5px dashed var(--oh-label-3)", opacity: 0.55 }} />
      <Box
        sx={{ position: "absolute", left: 0, bottom: 7, width: pos(at), borderTop: "1.5px solid var(--oh-accent)", transition: "width 700ms cubic-bezier(0.3, 0.7, 0.2, 1)" }}
      />
      {stops.map((s, i) => (
        <Box
          key={s}
          sx={{
            position: "absolute",
            left: pos(i),
            bottom: 3,
            width: 9,
            height: 9,
            ml: "-4.5px",
            borderRadius: "50%",
            bgcolor: i <= at ? "var(--oh-accent)" : "var(--oh-content)",
            border: "1.5px solid",
            borderColor: i <= at ? "var(--oh-accent)" : "var(--oh-label-3)",
            transition: "background-color 300ms 400ms",
          }}
        />
      ))}
      <Box
        sx={{
          position: "absolute",
          left: pos(at),
          bottom: 12,
          ml: "-16px",
          display: "flex",
          transition: "left 700ms cubic-bezier(0.3, 0.7, 0.2, 1)",
          "@media (prefers-reduced-motion: reduce)": { transition: "none" },
        }}
      >
        <Pip state={working ? "working" : "idle"} size={32} />
      </Box>
    </Box>
  );
}
