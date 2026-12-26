import { Button, Drawer } from "@mui/material";
import type { Ask } from "../link/link";
import { useLink } from "../link/LinkContext";
import { Pip } from "../../../src/art/pip/Pip";
import { HoldFeather } from "./HoldFeather";

/** One question from Pip, with all of what would happen, and the two answers a phone may give. */
export function AskSheet({ ask, onClose, onAnswered }: { ask: Ask | null; onClose: () => void; onAnswered: (ask: Ask) => void }) {
  const link = useLink();
  const answer = (a: "allow" | "deny") => {
    if (!ask) return;
    link.answer(ask.id, a);
    onAnswered(ask);
  };
  return (
    <Drawer anchor="bottom" open={!!ask} onClose={onClose} slotProps={{ paper: { className: "ask-sheet", "aria-labelledby": "ask-title" } }}>
      {ask && (
        <>
          <span className="ask-pip"><Pip size={112} state="listening" id="ask" /></span>
          <h2 id="ask-title" className="oh-display">{ask.title}</h2>
          <p className="ask-why">{ask.why}</p>
          <div className="ask-detail" tabIndex={0} role="group" aria-label="What will run">
            <code className="selectable">{ask.detail}</code>
            <span>in {ask.place}</span>
          </div>
          <HoldFeather key={ask.id} width={Math.min(330, window.innerWidth - 56)} onYes={() => answer("allow")} />
          <Button className="wide" variant="outlined" onClick={() => answer("deny")}>Deny</Button>
          <p className="ask-note">“Always allow” can only be set on your Mac.</p>
        </>
      )}
    </Drawer>
  );
}
