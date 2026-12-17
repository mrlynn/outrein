import { Button, Dialog, DialogContent, Stack } from "@mui/material";
import { OutreinStory } from "../art/OutreinStory";
import { version } from "../../package.json";

export default function AboutOutrein({ close }: { close: () => void }) {
  return <Dialog open onClose={close} aria-labelledby="story-title" maxWidth="md" fullWidth>
    <Stack direction="row"
      sx={{ alignItems: "center", justifyContent: "space-between", px: 2, py: .75, fontSize: 13, color: "var(--oh-label-2)", bgcolor:"var(--oh-content)" }}>
      <span>Outrein {version}　·　MIT License</span>
      <Button onClick={close}>Done</Button>
    </Stack>
    <DialogContent dividers sx={{ p: 0, bgcolor: "var(--oh-content)" }}>
      <OutreinStory desktop source="https://github.com/mrlynn/openharness" />
    </DialogContent>
  </Dialog>;
}
