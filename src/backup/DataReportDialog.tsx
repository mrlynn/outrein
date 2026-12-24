import { Box, Button, Dialog, DialogActions, DialogContent, Typography } from "@mui/material";
import { formatBytes } from "../api";
import { typeScale } from "../design/tokens";
import { day, describeCounts, type DataReport } from "./types";

function List({ title, items, hint }: { title: string; items: string[]; hint?: string }) {
  if (!items.length) return null;
  return (
    <Box sx={{ mt: 2 }}>
      <Typography component="h3" sx={{ fontSize: typeScale.small, fontWeight: 600, color: "var(--oh-label-2)" }}>
        {title}
      </Typography>
      {items.map((i) => (
        <Typography key={i} sx={{ fontSize: typeScale.body, lineHeight: 1.5, overflowWrap: "anywhere" }}>
          {i}
        </Typography>
      ))}
      {hint && <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)" }}>{hint}</Typography>}
    </Box>
  );
}

const TITLES = { restored: "Your backup is back", back: "Your earlier data is back", failed: "Your data hasn't changed" };

/** Shown once, after Outrein opened with other data, or couldn't. */
export function DataReportDialog({ report, onClose, onModels }: { report: DataReport | null; onClose: () => void; onModels: () => void }) {
  if (!report) return null;
  return (
    <Dialog open onClose={onClose} maxWidth="xs" fullWidth aria-labelledby="data-report-title">
      <DialogContent>
        <Typography id="data-report-title" component="h2" className="oh-display" sx={{ fontSize: typeScale.title2, fontWeight: 600, mb: 1 }}>
          {TITLES[report.what]}
        </Typography>
        <Typography sx={{ fontSize: typeScale.body, lineHeight: 1.5 }}>
          {report.what === "failed"
            ? report.message
            : `${describeCounts(report.counts)}${report.createdAt ? `, as of ${day(report.createdAt)}` : ""}. What you had before is under Settings › General, if you want it back.`}
        </Typography>
        <List title="Models to download again" items={report.models.map((m) => (m.bytes ? `${m.name} · ${formatBytes(m.bytes)}` : m.name))} />
        <List title="Keys to add again" items={report.keys} hint="Connections without their key are switched off until you add it." />
        <List title="Folders that aren't on this Mac" items={report.missingFolders} hint="Choose the folder again in the project or chat that uses it." />
      </DialogContent>
      <DialogActions>
        {report.models.length > 0 && <Button onClick={onModels}>Open the Model hub</Button>}
        <Button variant="contained" disableElevation onClick={onClose}>
          Done
        </Button>
      </DialogActions>
    </Dialog>
  );
}
