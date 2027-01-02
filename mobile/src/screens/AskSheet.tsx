import { useState } from "react";
import { Button, Drawer } from "@mui/material";
import type { Ask, FileChange } from "../link/link";
import { useLink } from "../link/LinkContext";
import { Pip } from "../../../src/art/pip/Pip";
import { Changes } from "./Changes";
import { HoldFeather } from "./HoldFeather";

/** One question from Pip, with all of what would happen, and the two answers a phone may give. */
export function AskSheet({ ask, onClose, onAnswered }: { ask: Ask | null; onClose: () => void; onAnswered: (ask: Ask) => void }) {
  const link = useLink();
  const answer = (a: "allow" | "deny", files?: string[]) => {
    if (!ask) return;
    link.answer(ask.id, a, files);
    onAnswered(ask);
  };
  const files = ask?.files?.length ? ask.files : null;
  return (
    <Drawer anchor="bottom" open={!!ask} onClose={onClose} slotProps={{ paper: { className: "ask-sheet", "aria-labelledby": "ask-title" } }}>
      {ask && (
        <>
          <span className="ask-pip"><Pip size={112} state="listening" id="ask" /></span>
          <h2 id="ask-title" className="oh-display">{ask.title}</h2>
          {ask.why && <p className="ask-why">{ask.why}</p>}
          {files
            ? <Edits key={ask.id} ask={ask} files={files} confirm={link.confirm} onYes={(picked) => answer("allow", picked)} />
            : (
              <div className="ask-detail" tabIndex={0} role="group" aria-label="What will run">
                <code className="selectable">{ask.detail}</code>
                {ask.place && <span>in {ask.place}</span>}
              </div>
            )}
          {!files && !ask.macOnly && (
            <HoldFeather key={ask.id} yes={ask.yes} confirm={link.confirm} width={featherWidth()} onYes={() => answer("allow")} />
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

export const featherWidth = () => Math.min(330, window.innerWidth - 56);

/** Files Pip wants to write. The feather waits until each one has been opened. */
function Edits({ ask, files, confirm, onYes }: { ask: Ask; files: FileChange[]; confirm: () => Promise<boolean>; onYes: (picked?: string[]) => void }) {
  const [open, setOpen] = useState<string | null>(files[0].path);
  const [read, setRead] = useState<ReadonlySet<string>>(new Set([files[0].path]));
  const [out, setOut] = useState<ReadonlySet<string>>(new Set());
  const show = (path: string | null) => {
    setOpen(path);
    if (path) setRead((r) => new Set(r).add(path));
  };
  const picking = !!ask.pick && files.length > 1;
  const picked = files.map((f) => f.path).filter((p) => !out.has(p));
  const next = picked.find((p) => !read.has(p));
  const yes = !ask.pick ? ask.yes : picked.length === files.length ? (files.length === 1 ? "apply it" : `apply ${files.length === 2 ? "both" : `all ${files.length}`}`) : `apply ${picked.length} of ${files.length}`;
  return (
    <>
      <Changes
        files={files}
        open={open}
        read={read}
        chosen={picking ? new Set(picked) : undefined}
        onOpen={show}
        onChoose={(path, on) => setOut((o) => {
          const now = new Set(o);
          if (on) now.delete(path);
          else now.add(path);
          return now;
        })}
      />
      {ask.place && <p className="ask-note">in {ask.place}</p>}
      {next
        ? <Button className="wide" variant="contained" disableElevation onClick={() => show(next)}>Read the next file</Button>
        : picked.length > 0 && <HoldFeather yes={yes} confirm={confirm} width={featherWidth()} onYes={() => onYes(ask.pick ? picked : undefined)} />}
    </>
  );
}
