import { Dialog, DialogContent } from "@mui/material";
import { BackupSheet, type BackupApi } from "./BackupSheet";
import { DataReportDialog } from "./DataReportDialog";
import { DataSection } from "./DataSection";
import { REPORT, STATE, SUMMARY } from "./fixture";

const api: BackupApi = {
  state: async () => STATE,
  pickSave: async () => null,
  pickOpen: async () => null,
  save: async () => SUMMARY,
  check: async () => SUMMARY,
  restore: async () => {},
  fresh: async () => {},
  cancel: () => {},
  reveal: () => {},
};
const io = { dataState: async () => STATE, bringBackData: async () => {}, forgetData: async () => {} };

/** The backup screens with made-up data, for `?preview=1&screen=backup…`. */
export function BackupPreview({ screen }: { screen: string }) {
  const sheet = (flow: "save" | "restore" | "fresh", preview: React.ComponentProps<typeof BackupSheet>["preview"]) => (
    <BackupSheet flow={flow} api={api} onClose={() => {}} preview={preview} />
  );
  switch (screen) {
    case "backup-progress":
      return sheet("save", { step: { at: "working", progress: { phase: "copying", done: 31_000_000, total: 74_000_000 } }, state: STATE });
    case "backup-saved":
      return sheet("save", { step: { at: "saved", summary: SUMMARY }, state: STATE });
    case "backup-restore":
      return sheet("restore", { step: { at: "confirm", summary: SUMMARY }, state: STATE });
    case "backup-fresh":
      return sheet("fresh", { state: STATE });
    case "backup-fresh-locked":
      return sheet("fresh", { state: { ...STATE, backup: null } });
    case "backup-report":
      return <DataReportDialog report={REPORT} onClose={() => {}} onModels={() => {}} />;
    case "backup-settings":
      return (
        <Dialog open maxWidth="sm" fullWidth>
          <DialogContent>
            <DataSection onFlow={() => {}} io={io} />
          </DialogContent>
        </Dialog>
      );
    default:
      return sheet("save", { state: STATE });
  }
}
