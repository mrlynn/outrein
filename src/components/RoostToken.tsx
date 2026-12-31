import { Box, Typography } from "@mui/material";
import type { RoostWork } from "../api";
import { AssistantBird } from "../art/AssistantBird";
import { cssVar } from "../design/tokens";

/** Two that would both be "Co". */
const SHORT: Record<string, string> = { Codex: "Cx", Copilot: "Cp" };

/** A round frame, so that a bird, an emoji and another app's letters all sit the same. */
export function RoostToken({ who, app, size }: { who: RoostWork["who"]; app?: string | null; size: number }) {
  return (
    <Box
      component="span"
      aria-hidden
      sx={{
        width: size,
        height: size,
        flex: "none",
        display: "grid",
        placeItems: "center",
        overflow: "hidden",
        borderRadius: "50%",
        border: `${size > 30 ? 1.5 : 1}px solid var(--oh-engrave)`,
        bgcolor: cssVar.elevated,
      }}
    >
      {app ? (
        <Typography component="span" className="oh-display" sx={{ fontSize: Math.round(size * 0.46), fontWeight: 600, lineHeight: 1, color: "var(--oh-engrave)" }}>
          {SHORT[app] ?? app.slice(0, 2)}
        </Typography>
      ) : (
        <AssistantBird who={who} size={Math.round(size * 0.8)} />
      )}
    </Box>
  );
}
