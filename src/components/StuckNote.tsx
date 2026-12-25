import { useState } from "react";
import { Box, Button, Menu, MenuItem, Typography } from "@mui/material";
import { formatBytes, type Handoff, type ModelEntry, type Stuck } from "../api";
import { cssVar, space, typeScale } from "../design/tokens";
import { CloudTerms } from "./CloudTerms";
import { Card } from "./design";
import { bigger } from "./HandoffNote";

export interface StuckActions {
  /** Starts a hint in the composer. Nothing is sent until the person sends it. */
  onHint: () => void;
  /** Carries on in this chat with a bigger model. */
  onStronger: (model: string) => void;
  onSmallerSteps: () => void;
  /** Keeps the answer as it is and puts the note away. */
  onKeep: () => void;
  /** Bigger installed models that fit. With none, that button is left out. */
  stronger: ModelEntry[];
}

/** Why a stuck turn stopped, and what to do next. */
export function StuckNote({
  stuck,
  actions,
  handoff,
  onHandoff,
  onCloud,
}: {
  stuck: Stuck;
  actions: StuckActions;
  /** The bigger model to suggest by name. It takes the place of the menu. */
  handoff?: Handoff | null;
  onHandoff?: () => void;
  /** Sends this one job to the cloud model the handoff offers. */
  onCloud?: () => void;
}) {
  const suggested = handoff && onHandoff ? handoff : null;
  const here = suggested && bigger(suggested);
  const cloud = onCloud ? suggested?.cloud : null;
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  return (
    <Card sx={{ mb: `${space[4]}px` }}>
      <Box role="group" aria-label="This turn stopped">
        <Typography role="status" sx={{ fontSize: typeScale.body, color: cssVar.label }}>
          {stuck.text}
        </Typography>
        <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mt: `${space[1]}px` }}>
          The work so far is still here. {suggested ? `${suggested.detail} ` : ""}How would you like to go on?
        </Typography>
        {cloud && <CloudTerms offer={cloud} />}
        <Box sx={{ display: "flex", flexWrap: "wrap", gap: `${space[2]}px`, mt: `${space[3]}px` }}>
          {here && (
            <Button size="small" variant="contained" disableElevation onClick={onHandoff}>
              Continue with {here}
            </Button>
          )}
          {cloud && (
            <Button size="small" variant="outlined" onClick={onCloud}>
              Send this one to {cloud.toName}
            </Button>
          )}
          <Button size="small" variant={here ? "outlined" : "contained"} disableElevation onClick={actions.onHint}>
            Try again with a hint
          </Button>
          {!suggested && actions.stronger.length > 0 && (
            <Button size="small" variant="outlined" aria-haspopup="menu" onClick={(e) => setAnchor(e.currentTarget)}>
              Use a stronger model
            </Button>
          )}
          <Button size="small" variant="outlined" onClick={actions.onSmallerSteps}>
            Break it into smaller steps
          </Button>
          <Button size="small" onClick={actions.onKeep}>
            Keep the best answer
          </Button>
        </Box>
      </Box>
      <Menu anchorEl={anchor} open={!!anchor} onClose={() => setAnchor(null)} slotProps={{ paper: { sx: { minWidth: 240, maxHeight: 320 } } }}>
        {actions.stronger.map((m) => (
          <MenuItem
            key={m.key}
            onClick={() => {
              setAnchor(null);
              actions.onStronger(m.key);
            }}
          >
            <Box sx={{ flex: 1, mr: `${space[4]}px` }}>{m.name}</Box>
            <Typography component="span" sx={{ fontSize: typeScale.small, color: cssVar.label2 }}>
              {formatBytes(m.size)}
            </Typography>
          </MenuItem>
        ))}
      </Menu>
    </Card>
  );
}
