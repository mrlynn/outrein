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
          {ask.why && <p className="ask-why">{ask.why}</p>}
          <div className="ask-detail" tabIndex={0} role="group" aria-label="What will run">
            <code className="selectable">{ask.detail}</code>
            {ask.place && <span>in {ask.place}</span>}
          </div>
          {!ask.macOnly && (
            <HoldFeather key={ask.id} yes={ask.yes} confirm={link.confirm} width={Math.min(330, window.innerWidth - 56)} onYes={() => answer("allow")} />
          )}
          {ask.no && <Button className="wide" variant="outlined" onClick={() => answer("deny")}>{ask.no}</Button>}
          {ask.macOnly
            ? <Button className="wide" onClick={onClose}>Close</Button>
            : ask.yes === "allow once" && <p className="ask-note">“Always allow” can only be set on your Mac.</p>}
        </>
      )}
    </Drawer>
  );
}
