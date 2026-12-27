import { useEffect, useRef, useState } from "react";
import { Button, InputBase } from "@mui/material";
import { isTauri } from "@tauri-apps/api/core";
import { Pip } from "../../../src/art/pip/Pip";
import { FlyingPip } from "../art/FlyingPip";
import { Land } from "../art/Land";
import { useLink, useMac } from "../link/LinkContext";
import { NO_CAMERA, readCode, stopReading } from "../scan";
import { chime, tick, visit } from "../touch";

/** Where the Mac app is. */
export const HOME = "https://outrein.com";

/** Meeting the Mac. Pip flies in, and lands once both screens agree on three words. */
export function Pair({ onLanded }: { onLanded: () => void }) {
  const link = useLink();
  const { paired, meeting, mac } = useMac();
  const [scanning, setScanning] = useState(false);
  const [typing, setTyping] = useState(false);
  const [code, setCode] = useState("");
  const [blind, setBlind] = useState(false);
  const landed = useRef(onLanded);
  landed.current = onLanded;
  useEffect(() => {
    if (!paired) return;
    chime();
    const t = window.setTimeout(() => landed.current(), 2400);
    return () => clearTimeout(t);
  }, [paired]);
  useEffect(() => stopReading, []);

  const step = paired ? "landed" : scanning ? "scanning" : (meeting?.is ?? (typing ? "typing" : "start"));

  const stopped = useRef(false);
  const start = async () => {
    link.cancelPair();
    stopped.current = false;
    // A browser has no camera to offer, so the demo goes straight on.
    if (!isTauri()) return link.pair("");
    setScanning(true);
    setBlind(false);
    const read = await readCode().catch((e) => {
      setBlind(e instanceof Error && e.message === NO_CAMERA);
      return null;
    });
    if (stopped.current) return;
    setScanning(false);
    if (read) {
      tick("medium");
      link.pair(read);
    } else setTyping(true);
  };
  const stop = (paste: boolean) => {
    stopped.current = true;
    stopReading();
    // Without a camera nothing comes back to say it stopped.
    setScanning(false);
    setTyping(paste);
  };

  if (step === "scanning")
    return (
      <main className="screen scan">
        <div className="scan-window"><span className="scan-pip"><Pip size={120} state="curious" id="scan" /></span></div>
        <div className="scan-words">
          <h1 className="oh-display">Point me at your Mac</h1>
          <p>The code is in Settings, under Phone.</p>
          <Button className="wide" variant="contained" onClick={() => stop(true)}>Paste a link instead</Button>
          <Button className="wide" onClick={() => stop(false)}>Cancel</Button>
        </div>
      </main>
    );

  return (
    <main className="screen pair" data-step={step}>
      <Land at="village" time="dawn" className="tall" />
      <div className="pair-pip">
        {step === "landed"
          ? <Pip size={200} state="done" id="pair" />
          : step === "refused"
            ? <Pip size={170} state="curious" id="pair" />
            : <span className="glide"><FlyingPip size={190} /></span>}
      </div>
      <div className="pair-words" key={step} role="status">
        {step === "start" && (
          <>
            <h1 className="oh-display">Pip lives on your Mac. Now she can visit.</h1>
            <p>In Outrein on your Mac, open Settings, then Phone, and choose <b>Add a phone</b>.</p>
            <Button className="wide" variant="contained" onClick={() => void start()}>Scan the code</Button>
            <Button className="wide" onClick={link.tour}>Look around first</Button>
            <Button className="quiet" onClick={() => visit(HOME)}>Get Outrein for your Mac</Button>
          </>
        )}
        {step === "typing" && (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              if (code.trim()) link.pair(code);
            }}
          >
            <h1 className="oh-display">Paste the link</h1>
            <p>{blind && "Outrein may not use the camera. You can change that in this phone’s settings, or do it this way. "}On your Mac, choose <b>Copy as a link</b> and paste it here.</p>
            <InputBase
              className="pair-link"
              fullWidth
              value={code}
              onChange={(e) => setCode(e.target.value)}
              placeholder="outrein://pair…"
              inputProps={{ "aria-label": "Link from your Mac", autoCapitalize: "off", autoCorrect: "off", spellCheck: false, enterKeyHint: "go" }}
            />
            <Button className="wide" type="submit" variant="contained" disabled={!code.trim()}>Connect</Button>
            <Button className="wide" onClick={() => setTyping(false)}>Back</Button>
          </form>
        )}
        {step === "calling" && (
          <>
            <h1 className="oh-display">On the way to your Mac</h1>
            <p>If your phone asks, let Outrein find devices on your network.</p>
            <Button className="wide" onClick={link.cancelPair}>Cancel</Button>
          </>
        )}
        {meeting?.is === "words" && step === "words" && (
          <>
            <h1 className="oh-display">{meeting.words}</h1>
            <p>Your Mac shows three words too. If they’re the same, choose <b>They match</b> there.</p>
            <Button className="wide" onClick={link.cancelPair}>They don’t match</Button>
          </>
        )}
        {meeting?.is === "refused" && step === "refused" && (
          <>
            <h1 className="oh-display">Not yet</h1>
            <p>{meeting.why}</p>
            <Button className="wide" variant="contained" onClick={() => void start()}>Scan a new code</Button>
            <Button className="wide" onClick={link.cancelPair}>Back</Button>
          </>
        )}
        {step === "landed" && (
          <>
            <h1 className="oh-display">There you are</h1>
            <p>{mac.name} knows this phone now. Your chats live there, and this phone keeps a copy of the latest ones.</p>
          </>
        )}
      </div>
    </main>
  );
}
