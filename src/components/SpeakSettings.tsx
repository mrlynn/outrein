import { useEffect, useState } from "react";
import { Box, Button, MenuItem, TextField, ToggleButton, ToggleButtonGroup, Typography } from "@mui/material";
import { api, type Voice } from "../api";
import { answerAloud, chosenVoice, setAnswerAloud, setChosenVoice, setVoicePace, speaker, useSpeakingId, voicePace, voicesFor, type Pace } from "../ui/speak";
import { setTalkBargeEnabled, setTalkBargeSensitivity, talkBargeEnabled, talkBargeSensitivity, type CutInSensitivity } from "../ui/talkBarge";
import { setTalkVoiceChoice, talkVoiceChoice, type TalkVoiceChoice } from "../ui/talkVoice";
import { setTalkTimingShown, talkTimingShown } from "../ui/talkTiming";
import { useNaturalVoice } from "../ui/naturalVoice";
import { NaturalVoiceCard } from "./NaturalVoice";
import { Setting } from "./Setting";

const TRY = "voice-try";
const QUALITY: Record<Voice["quality"], string> = { natural: " (Natural)", premium: " (Premium)", enhanced: " (Enhanced)", standard: "" };

/** How Pip sounds, and when it reads by itself. */
export function SpeakSettings() {
  const [aloud, setAloud] = useState(answerAloud);
  const [barge, setBarge] = useState(talkBargeEnabled);
  const [talkVoice, setTalkVoice] = useState<TalkVoiceChoice>(talkVoiceChoice);
  const [sensitivity, setSensitivity] = useState(talkBargeSensitivity);
  const [timing, setTiming] = useState(talkTimingShown);
  const [voices, setVoices] = useState<Voice[]>([]);
  const [voice, setVoice] = useState(chosenVoice);
  const [pace, setPace] = useState<Pace>(voicePace);
  const [problem, setProblem] = useState<string | null>(null);
  const trying = useSpeakingId() === TRY;
  const natural = useNaturalVoice();
  const here = natural?.ready && !natural.running;
  useEffect(() => {
    const load = () => void api.speakVoices().then((all) => setVoices(voicesFor(all))).catch(() => {});
    load();
    // Back from System Settings, maybe with a new voice.
    window.addEventListener("focus", load);
    return () => window.removeEventListener("focus", load);
  }, [here]);
  if (voices.length === 0) return null;
  const better = voices.some((v) => v.quality !== "standard");
  return (
    <Box>
      <Setting
        id="aloud-switch-help"
        checked={aloud}
        onChange={(on) => {
          setAloud(on);
          setAnswerAloud(on);
        }}
        title="Answer aloud when I dictate"
      >
        Ask by voice, and Pip reads the answer to you. Any reply also has a <b>Read aloud</b> button. The voice runs on this Mac, so nothing is sent anywhere.
      </Setting>
      <Setting
        id="talk-barge-switch-help"
        checked={barge}
        onChange={(on) => {
          setBarge(on);
          setTalkBargeEnabled(on);
        }}
        title="Cut in by speaking"
      >
        While Pip talks, start speaking and he stops and listens. If this Mac can't cancel the echo of his voice, Talk with Pip still takes turns, and you cut in by clicking him or pressing Space.
      </Setting>
      {barge && (
        <Box sx={{ mt: 1.5, ml: 7.25 }}>
          <Typography id="talk-barge-sensitivity-label" sx={{ fontSize: 15, fontWeight: 600 }}>
            Cut-in sensitivity
          </Typography>
          <Typography id="talk-barge-sensitivity-help" variant="body2" color="text.secondary" sx={{ mt: 0.25, mb: 1.25, maxWidth: 520 }}>
            Low waits for clearer speech, so a cough or a voice across the room is less likely to stop Pip. High cuts in sooner.
          </Typography>
          <ToggleButtonGroup
            exclusive
            size="small"
            value={sensitivity}
            aria-labelledby="talk-barge-sensitivity-label"
            aria-describedby="talk-barge-sensitivity-help"
            onChange={(_, v: CutInSensitivity | null) => {
              if (!v) return;
              setSensitivity(v);
              setTalkBargeSensitivity(v);
            }}
            sx={{
              "& .MuiToggleButton-root": { textTransform: "none", fontSize: 14, px: 2, py: 0.5, lineHeight: 1.3 },
              "& .MuiToggleButton-root.Mui-selected": { color: "var(--oh-accent)" },
            }}
          >
            <ToggleButton value="low">Low</ToggleButton>
            <ToggleButton value="normal">Normal</ToggleButton>
            <ToggleButton value="high">High</ToggleButton>
          </ToggleButtonGroup>
        </Box>
      )}
      <Box sx={{ mt: 2 }}>
        <Setting
          id="talk-timing-switch-help"
          checked={timing}
          onChange={(on) => {
            setTiming(on);
            setTalkTimingShown(on);
          }}
          title="Show response timing"
        >
          A small line in Talk with Pip, from the pause to the first sound, with each stage of the wait.
        </Setting>
      </Box>
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1.5, mt: 1.5, ml: 7.25, alignItems: "flex-end" }}>
        <TextField
          select
          size="small"
          label="Voice model"
          value={talkVoice}
          onChange={(e) => {
            const next = e.target.value as TalkVoiceChoice;
            setTalkVoice(next);
            setTalkVoiceChoice(next);
          }}
          sx={{ width: 280 }}
          slotProps={{ inputLabel: { shrink: true } }}
        >
          <MenuItem value="auto">Auto</MenuItem>
          <MenuItem value="off">Off — use the chat model</MenuItem>
          <MenuItem value="Qwen2.5-0.5B-Instruct">Qwen2.5 0.5B</MenuItem>
          <MenuItem value="Qwen2.5-1.5B-Instruct">Qwen2.5 1.5B</MenuItem>
          <MenuItem value="Qwen2.5-3B-Instruct">Qwen2.5 3B</MenuItem>
        </TextField>
      </Box>
      <Typography variant="body2" color="text.secondary" sx={{ mt: 1, ml: 7.25, maxWidth: 520 }}>
        Auto answers small talk on a small model, and hands real work to the chat model. On about 24 GB it uses Qwen2.5 0.5B; on 32 GB and up, Qwen2.5 3B. Off sends every spoken turn through the chat model, as before. On a Mac with 16 GB or less, Auto keeps one model and a short canned acknowledgement while work runs.
      </Typography>
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1.5, mt: 1.5, ml: 7.25, alignItems: "flex-end" }}>
        <TextField
          select
          size="small"
          label="Pip's voice"
          value={voices.some((v) => v.id === voice) ? voice : ""}
          onChange={(e) => {
            const id = e.target.value || null;
            setVoice(id);
            setChosenVoice(id);
            void speaker.warm().catch(() => {});
          }}
          sx={{ width: 230 }}
          slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}
        >
          <MenuItem value="">Best on this Mac</MenuItem>
          {voices.map((v) => (
            <MenuItem key={v.id} value={v.id}>
              {v.name.replace(/ \((Premium|Enhanced)\)$/, "")}
              {QUALITY[v.quality]}, {v.language}
            </MenuItem>
          ))}
        </TextField>
        <TextField
          select
          size="small"
          label="Speed"
          value={pace}
          onChange={(e) => {
            const next = e.target.value as Pace;
            setPace(next);
            setVoicePace(next);
            void speaker.warm().catch(() => {});
          }}
          sx={{ width: 120 }}
        >
          <MenuItem value="slow">Slower</MenuItem>
          <MenuItem value="normal">Normal</MenuItem>
          <MenuItem value="fast">Faster</MenuItem>
        </TextField>
        <Button
          size="small"
          onClick={() => {
            setProblem(null);
            if (trying) speaker.stop();
            else {
              // What went wrong before may be over.
              void api.speakNaturalRetry().catch(() => {});
              speaker.read(TRY, "Hello, I'm Pip. This is how I sound when I read to you.").catch((e: unknown) => setProblem(String(e)));
            }
          }}
        >
          {trying ? "Stop" : "Try it"}
        </Button>
      </Box>
      {problem && (
        <Typography role="alert" sx={{ mt: 1, ml: 7.25, fontSize: 13, color: "var(--oh-red)" }}>
          {problem}
        </Typography>
      )}
      <NaturalVoiceCard onGet={() => setVoice(null)} />
      {!better && !natural && (
        <Typography variant="body2" color="text.secondary" sx={{ mt: 1, ml: 7.25, maxWidth: 480 }}>
          macOS has far better voices, free to download. Open System Settings › Accessibility › Read &amp; Speak (Spoken Content before macOS 26), then the system voice, and pick one marked Premium or Enhanced.
        </Typography>
      )}
    </Box>
  );
}
