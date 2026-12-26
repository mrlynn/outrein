import { useEffect, useState } from "react";
import { Button } from "@mui/material";
import { Pip } from "../../../src/art/pip/Pip";
import { FlyingPip } from "../art/FlyingPip";
import { Land } from "../art/Land";
import { useLink } from "../link/LinkContext";
import { chime } from "../touch";

/** Meeting the Mac. Pip flies in, and lands once both screens agree on three words. */
export function Pair() {
  const link = useLink();
  const [step, setStep] = useState<"start" | "words" | "landed">("start");
  useEffect(() => {
    if (step !== "landed") return;
    chime();
    const t = window.setTimeout(link.pair, 2400);
    return () => clearTimeout(t);
  }, [step, link]);

  return (
    <main className="screen pair" data-step={step}>
      <Land at="village" time="dawn" className="tall" />
      <div className="pair-pip">
        {step === "landed" ? <Pip size={200} state="done" id="pair" /> : <span className="glide"><FlyingPip size={190} /></span>}
      </div>
      <div className="pair-words" key={step}>
        {step === "start" && (
          <>
            <h1 className="oh-display">Pip lives on your Mac. Now she can visit.</h1>
            <p>In Outrein on your Mac, choose <b>Add a phone</b>, then point this phone at the code.</p>
            <Button className="wide" variant="contained" onClick={() => setStep("words")}>Scan the code</Button>
            <Button className="wide" onClick={link.pair}>Look around first</Button>
          </>
        )}
        {step === "words" && (
          <>
            <h1 className="oh-display">marsh, wren, copper</h1>
            <p>Your Mac should show the same three words.</p>
            <Button className="wide" variant="contained" onClick={() => setStep("landed")}>They match</Button>
            <Button className="wide" onClick={() => setStep("start")}>They don’t match</Button>
          </>
        )}
        {step === "landed" && (
          <>
            <h1 className="oh-display">There you are</h1>
            <p>Your chats stay on your Mac. This phone just opens the window.</p>
          </>
        )}
      </div>
    </main>
  );
}
