import { useEffect, useRef, useState } from "react";
import { ButtonBase } from "@mui/material";
import CheckRounded from "@mui/icons-material/CheckRounded";
import CloseRounded from "@mui/icons-material/CloseRounded";
import VolumeOffRounded from "@mui/icons-material/VolumeOffRounded";
import VolumeUpRounded from "@mui/icons-material/VolumeUpRounded";
import { Feather } from "../art/Feather";
import { useMac } from "../link/LinkContext";
import { tick } from "../touch";
import type { Ears } from "../voice/ears";
import { answersAloud, mouth, pickedVoice, setAnswersAloud, voiceFor } from "../voice/mouth";

const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

/** The chat box while the person talks: their words as they come, and a feather that inks with their voice. */
export function Listening({ ears, typed, onCancel, onDone, onSend }: {
  ears: Ears;
  /** What was in the box before. */
  typed: string;
  onCancel: () => void;
  onDone: () => void;
  /** Done and sent in one tap. Absent while Pip still writes. */
  onSend?: () => void;
}) {
  const { choices, mac } = useMac();
  const [aloud, setAloud] = useState(answersAloud);
  const ready = ears.phase === "listening";
  const by = voiceFor(mac.awake ? (choices?.voices ?? []) : [], pickedVoice());
  useEffect(() => {
    if (aloud) mouth.warm(by);
  }, [aloud, by]);
  const page = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (page.current) page.current.scrollTop = page.current.scrollHeight;
  }, [ears.words]);
  return (
    <div className="listening">
      <div className="heard" ref={page}>
        {typed.trim() && <span>{typed.trimEnd()} </span>}
        {ears.words || <i>{ears.phase === "opening" ? "Opening the microphone" : "Pip is listening"}</i>}
      </div>
      <span className="aloud" role="status">{ready ? "Listening" : ""}</span>
      <div className="listening-bar">
        <ButtonBase className="add" type="button" aria-label="Cancel dictation" onClick={onCancel}><CloseRounded /></ButtonBase>
        <span className="voice-feather" aria-hidden><Feather width={104} seed={9} ink={ready ? 0.1 + ears.level * 0.88 : 0.1} /></span>
        <time aria-hidden>{clock(ears.seconds)}</time>
        <ButtonBase
          className="add"
          type="button"
          aria-pressed={aloud}
          aria-label="Answer aloud"
          onClick={() => {
            tick();
            setAnswersAloud(!aloud);
            setAloud(!aloud);
          }}
        >
          {aloud ? <VolumeUpRounded /> : <VolumeOffRounded />}
        </ButtonBase>
        <ButtonBase className="add" type="button" aria-label="Done" disabled={!ready} onClick={onDone}><CheckRounded /></ButtonBase>
        {onSend && (
          <ButtonBase className="send" type="button" aria-label="Send" disabled={!ready || !(ears.words || typed.trim())} onClick={onSend}>
            <Feather width={34} style={{ transform: "rotate(-38deg)" }} />
          </ButtonBase>
        )}
      </div>
    </div>
  );
}
