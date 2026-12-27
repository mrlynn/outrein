import { Button, Drawer } from "@mui/material";
import { Pip } from "../../../src/art/pip/Pip";
import { useLink, useMac } from "../link/LinkContext";
import { touring } from "../link/demo";

/** Which Mac this is, and the way out. */
export function MacSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const link = useLink();
  const { mac } = useMac();
  const tour = touring(link);
  const leave = () => {
    onClose();
    link.leave();
  };
  return (
    <Drawer anchor="bottom" open={open} onClose={onClose} slotProps={{ paper: { className: "ask-sheet", "aria-labelledby": "mac-title" } }}>
      <span className="ask-pip"><Pip size={112} state={mac.awake ? "idle" : "dreaming"} id="mac" /></span>
      <h2 id="mac-title" className="oh-display">{tour ? "Just looking around" : mac.name}</h2>
      <p className="ask-why">
        {tour
          ? "This Mac is made of paper, and so are its chats. Connect your own when you’re ready."
          : mac.awake
            ? "Connected, and only your two devices can read what they say. Your chats stay on the Mac, and this phone only shows them."
            : `Not answering right now. This phone keeps looking for it.${mac.tailscale ? " Away from home it needs Tailscale turned on, here and on the Mac." : ""}`}
      </p>
      {tour
        ? <Button className="wide" variant="contained" onClick={leave}>Connect your Mac</Button>
        : <Button className="wide" variant="outlined" color="error" onClick={leave}>Forget this Mac</Button>}
      <Button className="wide" onClick={onClose}>Close</Button>
    </Drawer>
  );
}
