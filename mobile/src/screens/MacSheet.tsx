import { useEffect, useState } from "react";
import { Button, Drawer } from "@mui/material";
import { Pip } from "../../../src/art/pip/Pip";
import { useLink, useMac } from "../link/LinkContext";
import { touring } from "../link/demo";
import { visit } from "../touch";
import { voice } from "../voice/core";
import { VoiceSheet } from "./VoiceSheet";

export const PRIVACY = "https://outrein.com/privacy";

/** Which Mac this is, and the way out. */
export function MacSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const link = useLink();
  const { mac } = useMac();
  const tour = touring(link);
  const [sound, setSound] = useState(false);
  const [can, setCan] = useState(false);
  useEffect(() => void voice.can().then(setCan, () => {}), []);
  const leave = () => {
    onClose();
    link.leave();
  };
  return (
    <>
    <Drawer anchor="bottom" open={open} onClose={onClose} slotProps={{ paper: { className: "ask-sheet", "aria-labelledby": "mac-title" } }}>
      <span className="ask-pip"><Pip size={112} state={mac.awake ? "idle" : "dreaming"} id="mac" /></span>
      <h2 id="mac-title" className="oh-display">{tour ? "Just looking around" : mac.name}</h2>
      <p className="ask-why">
        {tour
          ? "This Mac is made of paper, and so are its chats. Connect your own when you’re ready."
          : mac.awake
            ? "Connected, and only your two devices can read what they say. Your chats live on the Mac. This phone keeps a copy of the latest ones, to read when the Mac is away."
            : `Not answering right now. This phone keeps looking for it, and you can still read your latest chats.${mac.tailscale ? " Away from home it needs Tailscale turned on, here and on the Mac." : ""}`}
      </p>
      {tour
        ? <Button className="wide" variant="contained" onClick={leave}>Connect your Mac</Button>
        : <Button className="wide" variant="outlined" color="error" onClick={leave}>Forget this Mac</Button>}
      {can && <Button className="wide" variant="outlined" onClick={() => (onClose(), setSound(true))}>Pip’s voice</Button>}
      <Button className="wide" onClick={onClose}>Close</Button>
      <Button className="quiet" onClick={() => visit(PRIVACY)}>Privacy</Button>
    </Drawer>
    <VoiceSheet open={sound} onClose={() => setSound(false)} />
    </>
  );
}
