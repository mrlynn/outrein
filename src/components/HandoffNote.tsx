import { Box, Button, Typography } from "@mui/material";
import type { Handoff } from "../api";
import { cssVar, space, typeScale } from "../design/tokens";
import { CloudTerms } from "./CloudTerms";
import { Card } from "./design";

interface Props {
  handoff: Handoff;
  /** Carries on in this chat with the bigger model. Nothing switches before this. */
  onAccept: () => void;
  /** Sends this one job to the cloud. The chat keeps its own model. */
  onCloud?: () => void;
  onDecline: () => void;
}

/** The bigger model on this Mac, if there is one. Otherwise only the cloud was left to offer. */
export function bigger(handoff: Handoff): string | null {
  return handoff.cloud?.to === handoff.to ? null : handoff.toName;
}

/** Offers a bigger installed model when this one measured as weak at what a turn needed. */
export function HandoffNote({ handoff, onAccept, onCloud, onDecline }: Props) {
  const here = bigger(handoff);
  const cloud = onCloud ? handoff.cloud : null;
  if (!here && !cloud) return null;
  return (
    <Card sx={{ mb: `${space[4]}px` }}>
      <Box role="group" aria-label="A bigger model might help">
        <Typography role="status" sx={{ fontSize: typeScale.body, color: cssVar.label }}>
          {handoff.reason}
        </Typography>
        <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mt: `${space[1]}px` }}>{handoff.detail}</Typography>
        {cloud && <CloudTerms offer={cloud} />}
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: `${space[2]}px`, mt: `${space[3]}px` }}>
          {here && (
            <Button size="small" variant="contained" disableElevation onClick={onAccept}>
              Continue with {here}
            </Button>
          )}
          {cloud && (
            <Button size="small" variant="outlined" onClick={onCloud}>
              Send this one to {cloud.toName}
            </Button>
          )}
          <Button size="small" onClick={onDecline}>
            Not now
          </Button>
        </Box>
      </Box>
    </Card>
  );
}
