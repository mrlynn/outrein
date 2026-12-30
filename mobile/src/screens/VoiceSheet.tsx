import { useEffect, useState } from "react";
import { Button, Drawer, Switch } from "@mui/material";
import { useLink, useMac } from "../link/LinkContext";
import { tick } from "../touch";
import { OWN, answersAloud, mouth, pickVoice, pickedVoice, setAnswersAloud, voiceFor } from "../voice/mouth";
import { Choice } from "./WhoSheet";

const HELLO = "Hello, I’m Pip. This is how I sound.";
const COUNTRY: Record<string, string> = { "en-US": "American", "en-GB": "British" };

/** How Pip sounds, and when she speaks. */
export function VoiceSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const link = useLink();
  const { choices, mac } = useMac();
  const [aloud, setAloud] = useState(answersAloud);
  const [picked, setPicked] = useState(pickedVoice);
  useEffect(() => {
    if (!open) return;
    // It can be changed while dictating too.
    setAloud(answersAloud());
    link.look();
  }, [open, link]);
  const voices = choices?.voices ?? [];
  const now = voiceFor(voices, picked);
  const pick = (id: string) => {
    tick();
    pickVoice(id);
    setPicked(id);
    mouth.read("hello", HELLO, id === OWN || !mac.awake ? null : id);
  };
  const close = () => {
    mouth.stop();
    onClose();
  };
  return (
    <Drawer anchor="bottom" open={open} onClose={close} slotProps={{ paper: { className: "ask-sheet who-sheet", "aria-labelledby": "voice-title" } }}>
      <h2 id="voice-title" className="oh-display">Pip’s voice</h2>
      <label className="row choice">
        <span className="row-words"><b>Answer aloud when I dictate</b><span>Typed questions stay quiet</span></span>
        <Switch
          checked={aloud}
          onChange={(_, on) => {
            tick();
            setAnswersAloud(on);
            setAloud(on);
          }}
        />
      </label>
      <div role="radiogroup" aria-labelledby="voice-title">
        {voices.map((v) => (
          <Choice key={v.id} on={now === v.id} title={v.name} about={COUNTRY[v.language] ?? v.language} onPick={() => pick(v.id)} />
        ))}
        <Choice on={!now} title="This phone’s voice" about="Works when your Mac is away" onPick={() => pick(OWN)} />
      </div>
      <p className="ask-note">
        {voices.length
          ? `The named voices are made on ${mac.name} and sent only to this phone.`
          : "Your Mac can give Pip a natural voice. Get it there, in Settings under General. It needs the latest Outrein."}
      </p>
      <Button className="wide" variant="contained" onClick={close}>Done</Button>
    </Drawer>
  );
}
