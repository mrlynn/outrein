import { Box, Typography } from "@mui/material";
import type { RoostWork } from "../api";
import { AssistantBird } from "../art/AssistantBird";
import grokBotLight from "../assets/roost-logos/GrokBot_Mark_Black.svg";
import grokBotDark from "../assets/roost-logos/GrokBot_Mark_White.svg";
import { cssVar } from "../design/tokens";
import "./roostToken.css";

/** Two that would both be "Co". */
const SHORT: Record<string, string> = { Codex: "Cx", Copilot: "Cp" };

/** Official marks whose brand rules allow this use. The files stay as downloaded. */
const LOGOS: Record<string, { light: string; dark: string }> = {
  "Grok Bot": { light: grokBotLight, dark: grokBotDark },
};

/** A round frame, so that a bird, an emoji and another app's letters all sit the same. */
export function RoostToken({ who, app, size }: { who: RoostWork["who"]; app?: string | null; size: number }) {
  const logo = app ? LOGOS[app] : undefined;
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
      {logo ? (
        <Box component="span" sx={{ width: "100%", height: "100%", display: "grid", placeItems: "center" }}>
          <Box component="img" className="oh-roost-logo oh-roost-logo-light" src={logo.light} alt="" sx={{ gridArea: "1 / 1", width: "100%", height: "100%", objectFit: "contain" }} />
          <Box component="img" className="oh-roost-logo oh-roost-logo-dark" src={logo.dark} alt="" sx={{ gridArea: "1 / 1", width: "100%", height: "100%", objectFit: "contain" }} />
        </Box>
      ) : app ? (
        <Typography component="span" className="oh-display" sx={{ fontSize: Math.round(size * 0.46), fontWeight: 600, lineHeight: 1, color: "var(--oh-engrave)" }}>
          {SHORT[app] ?? app.slice(0, 2)}
        </Typography>
      ) : (
        <AssistantBird who={who} size={Math.round(size * 0.8)} />
      )}
    </Box>
  );
}
