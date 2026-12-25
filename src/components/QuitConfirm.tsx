import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import type { Job } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";

/** Native-style confirm shown when quitting would stop running work. */
export function QuitConfirm({
  jobs,
  onStay,
  onQuit,
}: {
  jobs: Job[] | null;
  onStay: () => void;
  onQuit: () => void;
}) {
  const open = !!jobs?.length;
  return (
    <Dialog
      open={open}
      onClose={onStay}
      aria-labelledby="quit-title"
      slotProps={{ paper: { sx: { borderRadius: `${radius.lg}px`, width: 400, maxWidth: "calc(100% - 32px)" } } }}
    >
      <DialogTitle id="quit-title" sx={{ fontSize: typeScale.title2, fontWeight: 600, pb: 0.5 }}>
        Quit Outrein?
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2, mb: 1.5, lineHeight: 1.45 }}>
          Quitting stops the work below. Closing the window leaves it running in the menu bar.
        </Typography>
        <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
          {(jobs ?? []).map((j) => (
            <Box component="li" key={j.id} sx={{ py: 0.6 }}>
              <Typography
                sx={{
                  fontSize: typeScale.body,
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {j.title}
              </Typography>
              {j.detail && (
                <Typography sx={{ fontSize: typeScale.small, color: cssVar.label2 }}>{j.detail}</Typography>
              )}
            </Box>
          ))}
        </Box>
      </DialogContent>
      <DialogActions sx={{ px: 2.5, pb: 2 }}>
        <Button onClick={onStay}>Keep working</Button>
        <Button color="error" variant="contained" onClick={onQuit}>
          Quit
        </Button>
      </DialogActions>
    </Dialog>
  );
}
