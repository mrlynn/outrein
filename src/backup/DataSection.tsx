import { useEffect, useState } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import { api, formatBytes } from "../api";
import { snapshotInterface } from "./interface";
import { day, describeCounts, type Aside, type DataFlow, type DataState } from "./types";

const WHY = { restore: "before restoring a backup", fresh: "before starting fresh", back: "when earlier data came back" };

export type DataIo = Pick<typeof api, "dataState" | "bringBackData" | "forgetData">;

/** Data that was set aside, with the way back and the way out. */
export function EarlierData({ io = api, quiet }: { io?: DataIo; /** Only the newest, without Delete: the first run. */ quiet?: boolean }) {
  const [state, setState] = useState<DataState | null>(null);
  const [asking, setAsking] = useState<{ what: "back" | "forget"; aside: Aside } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const load = () => io.dataState().then(setState).catch(() => {});
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [io]);
  if (!state?.asides.length) return null;

  const go = async () => {
    if (!asking) return;
    setBusy(true);
    setError("");
    try {
      if (asking.what === "back") await io.bringBackData(asking.aside.id, snapshotInterface());
      else {
        await io.forgetData(asking.aside.id);
        await load();
      }
      setAsking(null);
    } catch (e) {
      setError(String(e instanceof Error ? e.message : e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Box>
      {!quiet && (
        <Typography component="h4" sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>
          Earlier data on this Mac
        </Typography>
      )}
      {(quiet ? state.asides.slice(0, 1) : state.asides).map((a) => (
        <Box key={a.id} sx={{ display: "flex", alignItems: "center", gap: 1, py: 0.75 }}>
          <Box sx={{ flex: 1, minWidth: 0 }}>
            <Typography sx={{ fontSize: 14 }}>{quiet ? "Your earlier data is safe" : describeCounts(a.counts)}</Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
              {quiet ? describeCounts(a.counts) : `Set aside ${day(a.at)}, ${WHY[a.why]} · ${formatBytes(a.bytes)}`}
            </Typography>
          </Box>
          <Button size="small" onClick={() => setAsking({ what: "back", aside: a })}>
            Bring back
          </Button>
          {!quiet && (
            <Button size="small" color="error" onClick={() => setAsking({ what: "forget", aside: a })}>
              Delete…
            </Button>
          )}
        </Box>
      ))}
      <Dialog open={!!asking} onClose={busy ? undefined : () => setAsking(null)} maxWidth="xs" fullWidth aria-labelledby="earlier-title">
        <DialogTitle id="earlier-title" sx={{ fontSize: 17 }}>
          {asking?.what === "forget" ? "Delete this data for good?" : "Bring this data back?"}
        </DialogTitle>
        <DialogContent>
          <Typography sx={{ fontSize: 15, lineHeight: 1.5 }}>
            {asking && describeCounts(asking.aside.counts)}, set aside {asking && day(asking.aside.at)}.{" "}
            {asking?.what === "forget"
              ? "This can't be undone. Without a backup it is gone."
              : `What you have now is set aside the same way. ${state.reopens ? "Outrein then opens again by itself." : "Outrein then quits. Start it again to finish."}`}
          </Typography>
          {asking?.what === "forget" && asking.aside.unsavedWork.length > 0 && (
            <Typography sx={{ mt: 1, fontSize: 14, color: "var(--oh-red)" }}>
              It holds changes that were never committed, in {asking.aside.unsavedWork.join(", ")}.
            </Typography>
          )}
          {error && (
            <Typography role="alert" sx={{ mt: 1, fontSize: 14, color: "var(--oh-red)" }}>
              {error}
            </Typography>
          )}
        </DialogContent>
        <DialogActions>
          <Button disabled={busy} onClick={() => setAsking(null)}>
            Cancel
          </Button>
          <Button variant="contained" disableElevation disabled={busy} color={asking?.what === "forget" ? "error" : "primary"} onClick={() => void go()}>
            {asking?.what === "forget" ? "Delete" : "Bring back"}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}

/** Settings › General › Your data. */
export function DataSection({ onFlow, io }: { onFlow: (flow: DataFlow) => void; io?: DataIo }) {
  return (
    <Box>
      <Typography sx={{ fontSize: 15, fontWeight: 600 }}>Your data</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25, mb: 1, maxWidth: 520 }}>
        Save everything to one file, bring it back here or on another Mac, or see Outrein as a new person does.
      </Typography>
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, mb: 1 }}>
        {(
          [
            ["save", "Back up…"],
            ["restore", "Restore…"],
            ["fresh", "Start fresh…"],
          ] as const
        ).map(([flow, label]) => (
          <Box
            key={flow}
            component="button"
            type="button"
            onClick={() => onFlow(flow)}
            sx={{ height: 32, px: 1.5, border: 0, borderRadius: "10px", bgcolor: "var(--oh-fill)", color: "var(--oh-label)", font: "inherit", fontSize: 14, cursor: "pointer" }}
          >
            {label}
          </Box>
        ))}
      </Box>
      <EarlierData io={io} />
    </Box>
  );
}
