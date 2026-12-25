import { Box, Button, Typography } from "@mui/material";
import { AssistantBird } from "../art/AssistantBird";
import type { Profile } from "../api";
import { aboutLine } from "../ui/assistants";

export interface AssistantActions {
  /** The assistants there are now. One that was deleted since gets no card. */
  all: Profile[];
  talk: (p: Profile) => void;
  edit: (p: Profile) => void;
}

/** Under an answer: the assistant it made, as it is now, ready to talk to or change. */
export function MadeAssistant({ who, actions }: { who: Profile; actions: AssistantActions }) {
  return (
    <Box
      role="group"
      aria-label={`${who.name}, a new assistant`}
      sx={{
        display: "flex",
        flexWrap: "wrap",
        alignItems: "center",
        columnGap: 2,
        rowGap: 1.5,
        maxWidth: 680,
        mb: 2.5,
        px: 2,
        py: 1.75,
        borderRadius: "12px",
        bgcolor: "var(--oh-content)",
        boxShadow: "inset 0 0 0 0.5px var(--oh-separator)",
      }}
    >
      <AssistantBird who={who} size={72} />
      <Box sx={{ flex: "1 1 220px", minWidth: 0 }}>
        <Typography sx={{ fontFamily: "var(--oh-font-display)", fontSize: 21, lineHeight: 1.25 }}>{who.name}</Typography>
        <Typography sx={{ fontSize: 15, lineHeight: 1.4, color: "var(--oh-label-2)" }}>{aboutLine(who)}</Typography>
        {who.sample && <Typography sx={{ mt: 0.75, fontFamily: "var(--oh-font-display)", fontSize: 15, lineHeight: 1.4 }}>“{who.sample}”</Typography>}
      </Box>
      <Box sx={{ display: "flex", gap: 1, ml: "auto" }}>
        <Button onClick={() => actions.edit(who)}>Edit</Button>
        <Button variant="contained" disableElevation onClick={() => actions.talk(who)}>
          Talk to {who.name}
        </Button>
      </Box>
    </Box>
  );
}
