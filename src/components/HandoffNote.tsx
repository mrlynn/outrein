import { Box, Button, Typography } from "@mui/material";
import type { Handoff } from "../api";
import { cssVar, space, typeScale } from "../design/tokens";
import { Card } from "./design";

interface Props {
  handoff: Handoff;
  /** Carries on in this chat with the bigger model. Nothing switches before this. */
  onAccept: () => void;
  onDecline: () => void;
}

/** Offers a bigger installed model when this one measured as weak at what a turn needed. */
export function HandoffNote({ handoff, onAccept, onDecline }: Props) {
  return (
    <Card sx={{ mb: `${space[4]}px` }}>
      <Box role="group" aria-label="A bigger model might help">
        <Typography role="status" sx={{ fontSize: typeScale.body, color: cssVar.label }}>
          {handoff.reason}
        </Typography>
        <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mt: `${space[1]}px` }}>{handoff.detail}</Typography>
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: `${space[2]}px`, mt: `${space[3]}px` }}>
          <Button size="small" variant="contained" disableElevation onClick={onAccept}>
            Continue with {handoff.toName}
          </Button>
          <Button size="small" onClick={onDecline}>
            Not now
          </Button>
        </Box>
      </Box>
    </Card>
  );
}
