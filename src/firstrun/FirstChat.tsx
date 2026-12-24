import { Box, Typography } from "@mui/material";
import { FIRST_CHAT, type Starter } from "./starters";

/** Starter prompts on the first chat, after first run. */
export function FirstChat({ onPick }: { onPick: (s: Starter) => void }) {
  return (
    <Box component="section" aria-label="Try one of these" sx={{ mt: 2.5 }}>
      <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1.25 }}>Try one of these</Typography>
      <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", sm: "1fr 1fr" }, gap: 1.25 }}>
        {FIRST_CHAT.map((s) => (
          <Box
            key={s.title}
            component="button"
            type="button"
            onClick={() => onPick(s)}
            sx={{
              p: 1.5,
              display: "flex",
              flexDirection: "column",
              textAlign: "left",
              borderRadius: "14px",
              border: 0,
              bgcolor: "var(--oh-elevated)",
              boxShadow: "var(--oh-shadow-card)",
              color: "var(--oh-label)",
              font: "inherit",
              cursor: "pointer",
              "&:hover": { boxShadow: "0 0 0 1px var(--oh-accent), var(--oh-shadow-card)" },
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{s.title}</Typography>
            <Typography sx={{ mt: 0.25, fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.4 }}>{s.prompt}</Typography>
          </Box>
        ))}
      </Box>
    </Box>
  );
}
