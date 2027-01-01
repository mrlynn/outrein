import { useCallback, useEffect, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import { api, type RoostCopy } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { ErrorState, SectionHeader } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;

const FOR = { build: "", test: "For a test · ", review: "For a review · ", fix: "For a fix · " } as const;

/** Asks first, and says what stays and what goes. */
export function RemoveCopy({ folder, branch, disabled, onGone }: { folder: string; branch: string; disabled?: boolean; onGone: () => void }) {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const remove = async () => {
    setBusy(true);
    setError(null);
    try {
      await api.roostRemoveCopy(folder);
      setOpen(false);
      onGone();
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    }
    setBusy(false);
  };
  const ask = () => {
    setError(null);
    setOpen(true);
  };
  return (
    <>
      <Button size="small" disabled={disabled} aria-label={`Remove the copy on ${branch}`} onClick={ask} sx={{ px: 1 }}>
        Remove the copy
      </Button>
      {open && (
        <Dialog open onClose={() => !busy && setOpen(false)} maxWidth="xs" fullWidth aria-labelledby="remove-copy">
          <DialogTitle id="remove-copy" sx={{ fontSize: typeScale.title2, fontWeight: 600, pb: 0.5 }}>
            Remove this copy?
          </DialogTitle>
          <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
            {error && <ErrorState>{error}</ErrorState>}
            <Typography sx={{ ...NOTE, overflowWrap: "anywhere" }}>Everything that is committed stays in your project, on the branch {branch}.</Typography>
            <Typography sx={NOTE}>Files that Git ignores go, such as installed packages and local settings. The assistant can't go on with its conversation there.</Typography>
          </DialogContent>
          <DialogActions>
            <Button autoFocus disabled={busy} onClick={() => setOpen(false)}>
              Keep it
            </Button>
            <Button color="error" disabled={busy} onClick={() => void remove()}>
              {busy ? "Removing…" : "Remove"}
            </Button>
          </DialogActions>
        </Dialog>
      )}
    </>
  );
}

/** Every copy that is left, those of cards that left the board too. */
export function RoostCopies({ fixture }: { fixture?: RoostCopy[] }) {
  const [copies, setCopies] = useState<RoostCopy[]>(fixture ?? []);
  const [error, setError] = useState<string | null>(null);
  const look = useCallback(() => {
    if (!fixture) void api.roostCopies().then((all) => (setCopies(all), setError(null)), (e) => setError(String(e).replace(/^Error: /, "")));
  }, [fixture]);
  useEffect(() => {
    look();
    // What was open there is often settled in another window.
    window.addEventListener("focus", look);
    return () => window.removeEventListener("focus", look);
  }, [look]);
  if (!copies.length && !error) return null;
  return (
    <Box component="section" aria-label="Copies of your projects">
      <SectionHeader>Copies of your projects</SectionHeader>
      <Typography sx={{ ...NOTE, maxWidth: 620, mb: 1.5 }}>Assistants work in these when you start them from a card. They take up space until you remove them.</Typography>
      {error && <ErrorState>{error}</ErrorState>}
      <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
        {copies.map((c) => (
          <Box key={c.folder} component="li" aria-label={c.branch} sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 2, p: 2, "& + &": { borderTop: `1px solid ${cssVar.separator}` } }}>
            <Box sx={{ flex: "1 1 20rem", minWidth: 0, overflowWrap: "anywhere" }}>
              <Typography sx={{ fontSize: typeScale.body, fontWeight: 600, lineHeight: 1.4 }}>{c.branch}</Typography>
              <Typography sx={NOTE}>{FOR[c.job]}{c.folder}</Typography>
              {c.unsaved && <Typography sx={{ ...NOTE, color: cssVar.label }}>{c.unsaved} It can be removed once that is settled.</Typography>}
            </Box>
            <RemoveCopy folder={c.folder} branch={c.branch} disabled={!!c.unsaved} onGone={look} />
          </Box>
        ))}
      </Box>
    </Box>
  );
}
