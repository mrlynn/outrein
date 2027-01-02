import { useEffect, useState } from "react";
import { Box, FormControlLabel, Switch, Typography } from "@mui/material";
import { listen } from "@tauri-apps/api/event";
import { api, type PhoneAnswers } from "../api";
import { cssVar, typeScale } from "../design/tokens";
import { ErrorState, SectionHeader } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;

const SWITCH = { display: "flex", ml: -0.75, mr: 0, "& .MuiFormControlLabel-label": { fontSize: typeScale.body, color: cssVar.label } } as const;

const when = (ms: number) => new Date(ms).toLocaleString(undefined, { month: "long", day: "numeric", hour: "numeric", minute: "2-digit" });

type Said = PhoneAnswers["said"][number];
const what = (s: Said) => (s.did ? `${s.did === "start" ? "Started" : "Stopped"} ${s.who}` : `${s.yes ? "Yes" : "No"} to ${s.who}`);

/** Whether phones may answer Claude Code and Codex and start them, and what they did. Nothing when no phone may come in. */
export function RoostPhones({ able, fixture }: { /** Roost itself may answer one of them. */ able: boolean; fixture?: PhoneAnswers }) {
  const [known, setKnown] = useState<PhoneAnswers | null>(fixture ?? null);
  const [phones, setPhones] = useState(!!fixture);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const failed = (e: unknown) => setError(String(e).replace(/^Error: /, ""));
  useEffect(() => {
    if (fixture) return;
    const look = () => {
      void api.phoneStatus().then((s) => setPhones(s.phones.length > 0), failed);
      void api.phoneAnswers().then(setKnown, failed);
    };
    look();
    const unlisten = listen("phones-changed", look);
    unlisten.catch(() => {});
    return () => void unlisten.then((f) => f()).catch(() => {});
  }, [fixture]);
  if (!known || (!phones && !known.said.length)) return null;
  const choose = async (which: "on" | "starts", on: boolean) => {
    if (fixture) return setKnown({ ...known, [which]: on });
    setBusy(true);
    try {
      setKnown(await (which === "on" ? api.phoneLetAnswer(on) : api.phoneLetStart(on)));
      setError(null);
    } catch (e) {
      failed(e);
    }
    setBusy(false);
  };
  return (
    <Box component="section" aria-label="Your phones">
      <SectionHeader>Your phones</SectionHeader>
      {error && <ErrorState>{error}</ErrorState>}
      {phones && (
        <>
          <FormControlLabel
            sx={SWITCH}
            control={<Switch size="small" checked={known.on} disabled={busy} onChange={(_, next) => void choose("on", next)} />}
            label="Let my phones allow or deny Claude Code's and Codex's commands"
          />
          <Typography sx={{ ...NOTE, maxWidth: 620 }}>
            Every phone you added can then say yes once or no. A yes takes Face ID, a fingerprint or the passcode each time. That is checked on the phone, so remove a phone you lose, under Settings › Phone.
            {!able && " It starts to work once you let Roost itself answer one of them, above."}
          </Typography>
          <FormControlLabel
            sx={{ ...SWITCH, mt: 1.5 }}
            control={<Switch size="small" checked={known.starts} disabled={busy} onChange={(_, next) => void choose("starts", next)} />}
            label="Let my phones start and stop Claude Code and Codex"
          />
          <Typography sx={{ ...NOTE, maxWidth: 620 }}>
            Only on your own cards, with the limits Roost has here. The phone shows what would start, and that takes Face ID, a fingerprint or the passcode each time. Stopping doesn't.
          </Typography>
        </>
      )}
      {known.said.length > 0 && (
        <Box component="ul" aria-label="Done from a phone" sx={{ ...NOTE, listStyle: "none", m: 0, mt: 1.5, p: 0, maxWidth: 620, "& li": { py: 0.75, borderTop: `1px solid ${cssVar.separator}`, overflowWrap: "anywhere" } }}>
          {known.said.map((s) => (
            <li key={`${s.at} ${s.title}`}>
              <Box component="span" sx={{ color: cssVar.label }}>{`${what(s)}, ${s.title}`}</Box>
              <br />
              {`${when(s.at)}, from ${s.phone}${s.arrived ? "" : ". It may not have arrived"}`}
            </li>
          ))}
        </Box>
      )}
    </Box>
  );
}
