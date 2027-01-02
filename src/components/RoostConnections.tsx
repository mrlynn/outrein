import { useEffect, useState } from "react";
import { Box, Button, FormControlLabel, Switch, Typography } from "@mui/material";
import { api, type PhoneAnswers, type RoostBoard, type RoostCloud, type RoostCopy, type RoostTool } from "../api";
import { cssVar, radius, typeScale } from "../design/tokens";
import { notifyEnabled } from "../notify";
import { NOTE_EXAMPLE, noteInstructions } from "../ui/roostNotes";
import { ErrorState, SectionHeader } from "./design";
import { RoostAlwaysAllow } from "./RoostAlwaysAllow";
import { RoostClouds } from "./RoostHand";
import { RoostCopies } from "./RoostCopies";
import { Page } from "./learn";
import { RoostPhones } from "./RoostPhones";
import { RoostToken } from "./RoostToken";
import { toolState, type Tools } from "./RoostTools";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const STEPS = { ...NOTE, m: 0, mt: 0.75, pl: 2.5, "& li": { pb: 0.25 } } as const;

function shares(t: RoostTool): string {
  switch (t.id) {
    case "claude-code":
    case "codex":
      return "It shares which sessions work, wait or are done, their folder and name, the kind of step they are on with the name of its file, and the command or question that waits for you. Never what you say there.";
    case "github":
      return "It shares your open pull requests that need you, and those that ask for your review, if they changed in the last 14 days. The board also gets the open issues of the repositories you work in.";
    default:
      return "It shares what it writes in its notes: the title of its work, the folder, how it goes, and what it asks you.";
  }
}

/** How to set one up, in the order it happens. */
function steps(t: RoostTool): string[] {
  if (t.id === "github") {
    const show = "Click Show GitHub. Outrein asks through gh, and never sees your sign-in.";
    return t.found ? [show] : ["Install GitHub's gh command, from cli.github.com.", "Run gh auth login in a terminal, and follow what it says.", show];
  }
  const install = t.found ? [] : [`Install ${t.name}, then come back here.`];
  const show = `Click Show ${t.name}. Outrein adds a small plugin to it, which leaves notes on this Mac.`;
  return t.id === "codex"
    ? [...install, show, "Use Codex once. It says that hooks need review. Look at Outrein's hooks, and trust them."]
    : [...install, show, "Start the sessions again that were already open. New ones work at once."];
}

function when(ms: number, now: number): string {
  const day = (t: number) => new Date(t).toDateString();
  return day(ms) === day(now)
    ? `at ${new Date(ms).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`
    : `on ${new Date(ms).toLocaleDateString(undefined, { month: "long", day: "numeric" })}`;
}

function status(t: RoostTool, now: number): string {
  const last = t.last ? ` Last heard ${when(t.last, now)}.` : "";
  if (!t.found) return `${t.id === "github" ? "The gh command isn't here, or isn't signed in." : `${t.name} isn't on this Mac.`}${last}`;
  if (t.choice === "on") return `${toolState(t)}${last}`;
  return `${t.choice === "off" ? "Turned off" : "Not shown yet"}. Nothing from it is read.${last}`;
}

/** What else to know before and after turning answers on. */
const ANSWERS: Record<string, [string, string]> = {
  "claude-code": ["This adds a second small plugin to Claude Code.", "Sessions that were already open need to be started again."],
  codex: ["This is for work you start from a card in Roost.", "This is for work you started from a card in Roost. The rest you answer in Codex."],
};

function Source({ tool: t, now, busy, choose, tell, answers }: { tool: RoostTool; now: number } & Pick<Tools, "busy" | "choose" | "tell" | "answers">) {
  const on = t.choice === "on";
  const setUp = !t.found || !t.choice;
  return (
    <Box component="li" aria-label={t.name} sx={{ display: "flex", flexWrap: "wrap", gap: 2, p: 2, "& + &": { borderTop: `1px solid ${cssVar.separator}` } }}>
      <RoostToken app={t.name} who={null} size={34} />
      <Box sx={{ flex: "1 1 20rem", minWidth: 0 }}>
        <Typography component="h3" sx={{ fontSize: typeScale.body, fontWeight: 600, lineHeight: 1.4 }}>
          {t.name}
        </Typography>
        <Typography role="status" sx={{ ...NOTE, color: cssVar.label }}>
          {status(t, now)}
        </Typography>
        <Typography sx={{ ...NOTE, mt: 0.5 }}>{shares(t)}</Typography>
        {on && (
          <FormControlLabel
            sx={{ mt: 0.75, ml: -0.75, "& .MuiFormControlLabel-label": { ...NOTE, color: cssVar.label } }}
            control={<Switch size="small" checked={t.alerts} onChange={(_, next) => void tell(t.id, next)} />}
            label={t.id === "github" ? "Notify me when a pull request needs me" : `Notify me when ${t.name} waits for me`}
          />
        )}
        {on && t.plugin && typeof t.answers === "boolean" && (
          <>
            <FormControlLabel
              sx={{ display: "flex", ml: -0.75, mr: 0, "& .MuiFormControlLabel-label": { ...NOTE, color: cssVar.label } }}
              control={<Switch size="small" checked={t.answers} disabled={!!busy} onChange={(_, next) => void answers(t.id, next)} />}
              label={`Let me allow or deny ${t.name}'s commands in Roost`}
            />
            <Typography sx={NOTE}>
              {t.answers
                ? `Roost shows the whole command, and only your click answers it. ${t.name} asks you too, and the first answer counts.`
                : `Roost never answers by itself, and ${t.name} still asks you too.`}{" "}
              {ANSWERS[t.id]?.[t.answers ? 1 : 0]}
            </Typography>
          </>
        )}
        {setUp && (
          <Box component="ol" aria-label={`Set up ${t.name}`} sx={STEPS}>
            {steps(t).map((s) => (
              <li key={s}>{s}</li>
            ))}
          </Box>
        )}
      </Box>
      <Box sx={{ display: "flex", gap: 0.5, alignSelf: "flex-start", "& button": { flex: "none" } }}>
        {on && !t.plugin && (
          <Button size="small" disabled={!!busy} onClick={() => void choose(t.id, true)}>
            Add the plugin
          </Button>
        )}
        {(on || t.found) && (
          <Button size="small" aria-label={on ? `Turn off ${t.name}` : undefined} disabled={!!busy} onClick={() => void choose(t.id, !on)}>
            {busy === t.id ? "One moment…" : on ? "Turn off" : `Show ${t.name}`}
          </Button>
        )}
      </Box>
    </Box>
  );
}

/** Projects the board can be about, each with a way to leave it off entirely. */
function Projects({ fixture }: { fixture?: RoostBoard["projects"] }) {
  const [places, setPlaces] = useState<RoostBoard["projects"] | null>(fixture ?? null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (fixture) return;
    void api.roostProjects().then(setPlaces, (e) => setError(String(e).replace(/^Error: /, "")));
  }, [fixture]);
  if (!places?.length) return null;
  const hide = async (id: string, hidden: boolean) => {
    setBusy(id);
    setPlaces((ps) => ps && ps.map((p) => (p.id === id ? { ...p, hidden } : p)));
    if (!fixture) {
      try {
        await api.roostHideProject(id, hidden);
        setError(null);
      } catch (e) {
        setError(String(e).replace(/^Error: /, ""));
      }
    }
    setBusy(null);
  };
  return (
    <Box component="section" aria-label="Projects">
      <SectionHeader>Projects</SectionHeader>
      <Typography sx={{ ...NOTE, maxWidth: 620, mb: 1 }}>
        A hidden project leaves the board, the menu and Today. Hiding it changes nothing on GitHub and stops no work; what still needs you there is pointed out.
      </Typography>
      {error && <ErrorState>{error}</ErrorState>}
      <Box component="ul" aria-label="Projects" sx={{ listStyle: "none", m: 0, p: 0, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
        {places.map((p) => (
          <Box component="li" key={p.id} aria-label={p.name} sx={{ display: "flex", alignItems: "center", gap: 2, p: 2, "& + &": { borderTop: `1px solid ${cssVar.separator}` } }}>
            <Typography sx={{ flex: 1, fontSize: typeScale.body, fontWeight: 600 }}>{p.name}</Typography>
            <FormControlLabel
              sx={{ mr: 0, "& .MuiFormControlLabel-label": { ...NOTE, color: cssVar.label } }}
              control={<Switch size="small" checked={!p.hidden} disabled={busy === p.id} onChange={(_, shown) => void hide(p.id, !shown)} />}
              label={p.hidden ? "Hidden" : "Shown"}
            />
          </Box>
        ))}
      </Box>
    </Box>
  );
}

/** Everything Roost can show, with a way to turn each on or off and to add more. */
export function RoostConnections({ tools, busy, error, choose, tell, answers, heard, folder: known, copies, clouds, projects, phones, now = Date.now(), onBack }: Tools & {
  heard: Set<string>;
  folder?: string;
  copies?: RoostCopy[];
  clouds?: RoostCloud[];
  /** Made-up projects, for previews. */
  projects?: RoostBoard["projects"];
  phones?: PhoneAnswers;
  now?: number;
  onBack: () => void;
}) {
  const [folder, setFolder] = useState(known ?? "");
  const [copied, setCopied] = useState("");
  useEffect(() => {
    if (!known) void api.roostNotesFolder().then(setFolder, () => {});
  }, [known]);
  const copy = () => navigator.clipboard.writeText(noteInstructions(folder)).then(() => setCopied("Copied. Paste it to the assistant."), () => setCopied("Couldn't copy it."));
  return (
    <Page
      title="Connections"
      subtitle="Where Roost gets what it shows. Outrein's own work is always there. Everything else is up to you."
      actions={
        <Button size="small" onClick={onBack}>
          Back to Roost
        </Button>
      }
    >
      <Box sx={{ display: "flex", flexDirection: "column", gap: 4 }}>
        {error && <ErrorState>{error}</ErrorState>}
        <Box component="ul" aria-label="Sources" sx={{ listStyle: "none", m: 0, p: 0, borderRadius: `${radius.lg}px`, bgcolor: cssVar.elevated, boxShadow: cssVar.shadowCard }}>
          {tools.map((t) => (
            <Source key={t.id} tool={{ ...t, heard: t.heard || heard.has(t.id) }} now={now} busy={busy} choose={choose} tell={tell} answers={answers} />
          ))}
        </Box>
        {!notifyEnabled() && tools.some((t) => t.choice === "on" && t.alerts) && (
          <Typography role="status" sx={{ ...NOTE, mt: -2.5 }}>
            {"Notifications are off. Turn them on under Settings › General."}
          </Typography>
        )}
        <RoostPhones fixture={phones} able={tools.some((t) => t.choice === "on" && t.answers)} />
        <RoostClouds fixture={clouds} github={tools.some((t) => t.id === "github" && t.choice === "on")} />
        <Projects fixture={projects} />
        <RoostAlwaysAllow />
        <RoostCopies fixture={copies} />
        <Box component="section" aria-label="Add another tool">
          <SectionHeader>Add another tool</SectionHeader>
          <Typography sx={{ ...NOTE, maxWidth: 620 }}>
            Any assistant that can write a file on this Mac can join. It keeps one small note for each piece of work, and then has a perch of its own. Copy the instructions and paste them to the assistant.
          </Typography>
          <Box sx={{ display: "flex", alignItems: "center", flexWrap: "wrap", gap: 1.5, my: 1.5 }}>
            <Button size="small" variant="contained" disabled={!folder} onClick={() => void copy()}>
              Copy the instructions
            </Button>
            <Typography role="status" sx={NOTE}>
              {copied}
            </Typography>
          </Box>
          <Typography sx={NOTE}>A note looks like this:</Typography>
          <Box
            component="pre"
            tabIndex={0}
            aria-label="An example note"
            sx={{ m: 0, mt: 0.75, p: 2, overflowX: "auto", borderRadius: `${radius.lg}px`, border: `1px solid ${cssVar.separator}`, fontFamily: "var(--oh-mono)", fontSize: typeScale.small, lineHeight: 1.5 }}
          >
            {NOTE_EXAMPLE}
          </Box>
          {folder && <Typography sx={{ ...NOTE, mt: 1, overflowWrap: "anywhere" }}>{`Notes go in ${folder}`}</Typography>}
        </Box>
      </Box>
    </Page>
  );
}
