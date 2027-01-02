import { useEffect, useRef, useState } from "react";
import { Button, ButtonBase, Drawer, IconButton, InputBase } from "@mui/material";
import ArrowBackRounded from "@mui/icons-material/ArrowBackIosNewRounded";
import CheckRounded from "@mui/icons-material/CheckRounded";
import CloseRounded from "@mui/icons-material/CloseRounded";
import RemoveRounded from "@mui/icons-material/RemoveRounded";
import { LiveEdge } from "../../../src/components/RoostLive";
import { RoostToken } from "../../../src/components/RoostToken";
import { duration } from "../../../src/ui/activityFeed";
import { ago, WORDS } from "../../../src/ui/roost";
import type { Card, Command, Glance, Proof, Roost, Stage, StartJob } from "../link/link";
import { useLink, useMac } from "../link/LinkContext";
import { tick, visit } from "../touch";
import { featherWidth } from "./AskSheet";
import { Bird } from "./Bird";
import { HoldFeather } from "./HoldFeather";
import { canShow, forJob, StartWork } from "./StartWork";

type Starter = NonNullable<Roost["starters"]>[number];

const STAGES: { id: Stage; name: string; none: string }[] = [
  { id: "ideas", name: "Ideas", none: "No open issues, and no cards of your own." },
  { id: "ready", name: "Ready", none: "Nothing is lined up. Move an idea here to say you want it next." },
  { id: "working", name: "Working", none: "Nobody is at work on a card." },
  { id: "checking", name: "Checking", none: "No pull request is open." },
  { id: "done", name: "Done", none: "Nothing was finished today yet." },
];

const count = (n: number, one: string, many: string) => (n === 1 ? `One ${one}` : `${WORDS[n] ?? n} ${many}`);

/** Roost in one line, for the first screen. */
export function roostLine({ waiting, working, pulls }: Glance): string {
  if (waiting.length) return waiting.length === 1 ? `${waiting[0]} needs you` : `${count(waiting.length, "", "sessions")} need you`;
  if (pulls) return count(pulls, "pull request needs you", "pull requests need you");
  if (working.length) return working.length === 1 ? `${working[0]} is at work` : `${count(working.length, "", "sessions")} at work`;
  return "No other assistant needs you";
}

/** Where to begin: what needs the person, then what goes on, then what is there. Nobody stands still for a pull request. */
export function firstStage({ cards }: Roost): Stage {
  const on = cards.find((c) => c.needs && !c.needs.link) ?? cards.find((c) => c.needs) ?? cards.find((c) => c.doing.length);
  return on?.stage ?? (["checking", "working", "ready", "ideas"] as const).find((s) => cards.some((c) => c.stage === s)) ?? "ideas";
}

/** It still needs the person: what this phone has answered doesn't. */
const waits = (c: Card) => !!c.needs && !c.needs.answered;

/** The cards with all these words in the title, or with this number. */
export function found(cards: Card[], query: string): Card[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const numbers = (c: Card) => [/\d+$/.exec(c.place)?.[0], ...c.pulls.map((p) => String(p.number))];
  return cards.filter((c) => words.every((w) => c.title.toLowerCase().includes(w) || c.id === w || numbers(c).includes(w.replace(/^#/, ""))));
}

/** The assistants on a card, close together. */
export function Faces({ who, size = 28 }: { who: Card["who"]; size?: number }) {
  if (!who.length) return null;
  return (
    <span className="faces" role="img" aria-label={who.map((w) => w.name).join(" and ")}>
      {who.slice(0, 4).map((w) => (
        <RoostToken key={w.name} who={w.app ? null : { id: w.name, name: w.name, look: w.look ?? undefined, icon: w.icon ?? undefined } as Parameters<typeof RoostToken>[0]["who"]} app={w.app} size={size} />
      ))}
    </span>
  );
}

/** Work of every assistant on the Mac, in the stage it has reached. To look at, and to say what comes next. */
export function RoostScreen({ onBack, onChat }: { onBack: () => void; onChat: (id: string) => void }) {
  const link = useLink();
  const { roost, glance, mac } = useMac();
  const [picked, setPicked] = useState<Stage | null>(null);
  const [query, setQuery] = useState("");
  const [shown, setShown] = useState<string | null>(null);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    link.watch(true);
    return () => link.watch(false);
  }, [link]);
  useEffect(() => {
    const timer = window.setInterval(() => setNow(Date.now()), 5000);
    return () => clearInterval(timer);
  }, []);
  // It stays where it began, so that a wait somewhere else doesn't turn the page.
  if (roost && !picked) setPicked(firstStage(roost));

  const stages = useRef<HTMLDivElement>(null);
  const here = !!roost;
  useEffect(() => {
    stages.current?.querySelector('[aria-pressed="true"]')?.scrollIntoView?.({ inline: "center", block: "nearest" });
  }, [picked, here]);

  const stage = picked ?? "ideas";
  const needs = roost?.cards.filter(waits).length ?? 0;
  const live = roost?.cards.filter((c) => c.doing.length).length ?? 0;
  const searching = query.trim() !== "";
  const cards = !roost ? [] : searching ? found(roost.cards, query) : roost.cards.filter((c) => c.stage === stage);
  const more = roost && !searching ? roost.counts[stage] - cards.length : 0;
  const cut = roost ? Object.values(roost.counts).reduce((a, b) => a + b, 0) > roost.cards.length : false;
  const open = roost?.cards.find((c) => c.id === shown) ?? null;
  // Once the Mac is there, no glance means that it is too old.
  const waiting = !mac.awake
    ? mac.looking ? "Looking for your Mac." : "Your Mac isn’t answering. Roost shows what is going on right now, so it comes back when your Mac does."
    : !glance ? "Update Outrein on your Mac to see Roost here." : "Getting the board from your Mac.";

  return (
    <main className="screen chat roost">
      <header className="chat-bar">
        <IconButton onClick={onBack} aria-label="Back"><ArrowBackRounded /></IconButton>
        <div><h1 className="oh-display">Roost</h1></div>
      </header>
      {!roost
        ? <p className="note missing" role="status">{waiting}</p>
        : (
          <div className="scroll">
            <section className="roost-hello">
              <span className="roost-pip"><Bird size={92} state={needs ? "listening" : live ? "working" : "idle"} id="roost" /></span>
              <h2 className="oh-display">{needs ? count(needs, "card needs you", "cards need you") : "Nothing needs you"}</h2>
              <p>
                {live ? `${count(live, "card is", "cards are")} being worked on.` : "Nobody is at work on a card right now."}
                {roost.hidden > 0 && ` ${count(roost.hidden, "card of a hidden project needs", "cards of hidden projects need")} you. See Roost on your Mac.`}
                {roost.github === "asking" && " Asking GitHub."}
                {roost.github === "silent" && " GitHub didn’t answer, so issues and pull requests are missing."}
                {roost.github === "off" && " Turn GitHub on under Connections on your Mac to see issues and pull requests too."}
              </p>
            </section>
            <InputBase className="roost-find" value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Find a card" type="search" inputProps={{ "aria-label": "Find a card by title or number", enterKeyHint: "search" }} />
            {!searching && (
              <div className="stages" ref={stages} role="group" aria-label="Stage">
                {STAGES.map((s) => {
                  const wait = roost.cards.some((c) => c.stage === s.id && waits(c));
                  return (
                    <ButtonBase key={s.id} aria-pressed={s.id === stage} data-needs={wait || undefined} onClick={() => (tick(), setPicked(s.id))}>
                      {s.name} <span>{roost.counts[s.id]}</span>
                      {wait && <i className="aloud">, needs you</i>}
                    </ButtonBase>
                  );
                })}
              </div>
            )}
            <ul className="cards" aria-label={searching ? "Found" : STAGES.find((s) => s.id === stage)!.name}>
              {cards.map((c) => <li key={c.id}><CardRow card={c} now={now} stage={searching} onOpen={() => setShown(c.id)} /></li>)}
            </ul>
            {!cards.length && <p className="note missing">{searching ? `No card has that title or number.${cut ? " There are more on your Mac." : ""}` : STAGES.find((s) => s.id === stage)!.none}</p>}
            {more > 0 && <p className="note missing">{more} more on your Mac.</p>}
          </div>
        )}
      <CardSheet card={open} starters={canShow(roost?.starters)} now={now} onClose={() => setShown(null)} onChat={onChat} />
    </main>
  );
}

function CardRow({ card: c, now, stage, onOpen }: { card: Card; now: number; stage: boolean; onOpen: () => void }) {
  return (
    <ButtonBase className="roost-card" data-needs={waits(c) || undefined} onClick={onOpen}>
      {c.doing.length > 0 && <LiveEdge />}
      <span className="roost-card-top">
        <span className="row-words">
          <b>{c.title}</b>
          <span>{[c.place, stage && STAGES.find((s) => s.id === c.stage)!.name].filter(Boolean).join(" · ")}</span>
        </span>
        <Faces who={c.who} />
      </span>
      <State card={c} now={now} />
      {c.needs?.command && <code>{c.needs.command.text}</code>}
      {c.pulls.slice(0, 1).map((p) => <Proofs key={p.number} pull={p} />)}
    </ButtonBase>
  );
}

/** What it waits for, what goes on, or else what happened last. */
function State({ card: c, now }: { card: Card; now: number }) {
  return (
    <>
      {c.begun && <span className="roost-last" role="status">Started. Your Mac shows it here in a moment.</span>}
      {c.needs?.answered && <span className="roost-last" role="status">{c.needs.answered === "yes" ? "You allowed it once." : "You said no."} Your Mac is passing it on.</span>}
      {c.needs && waits(c) && <span className="roost-needs">{c.needs.text}{c.needs.since !== null && <>, <time>{duration(c.needs.since, now).replace(/^Less/, "less")}</time></>}</span>}
      {c.doing.map((d, i) => <span key={i} className="roost-doing"><b>{d.text}.</b> {d.step}{d.step && d.at !== null && ", "}{d.at !== null && <time>{d.step ? ago(d.at, now) : `Started ${ago(d.at, now)}`}</time>}</span>)}
      {!c.needs && !c.doing.length && !c.begun && c.last && <span className="roost-last">{c.last.text} {ago(c.last.at, now).replace(/^Less/, "less")}</span>}
    </>
  );
}

const SAID: Record<"test" | "review", Record<Proof, string>> = {
  test: { good: "Tested", bad: "Testing found problems", old: "Tested before it changed" },
  review: { good: "Reviewed", bad: "Review found problems", old: "Reviewed before it changed" },
};
const MARK = { good: CheckRounded, bad: CloseRounded, old: RemoveRounded };

function Proofs({ pull }: { pull: Card["pulls"][number] }) {
  const all = (["test", "review"] as const).flatMap((job) => (pull[job] ? [{ job, is: pull[job] }] : []));
  if (!all.length) return null;
  return (
    <span className="proofs">
      {all.map(({ job, is }) => {
        const Mark = MARK[is];
        return <span key={job} data-is={is}><Mark aria-hidden />{SAID[job][is]}</span>;
      })}
    </span>
  );
}

function CardSheet({ card: c, starters, now, onClose, onChat }: { card: Card | null; starters: Starter[]; now: number; onClose: () => void; onChat: (id: string) => void }) {
  const link = useLink();
  const { mac } = useMac();
  const [job, setJob] = useState<StartJob | null>(null);
  useEffect(() => setJob(null), [c?.id]);
  const needs = c?.needs;
  const could = starters.length ? (c?.could ?? []) : [];
  const starting = could.find((x) => x.job === job);
  const chat = needs?.chat;
  const web = needs?.link ?? c?.pulls[0]?.link ?? c?.link;
  return (
    <Drawer anchor="bottom" open={!!c} onClose={onClose} slotProps={{ paper: { className: "ask-sheet who-sheet roost-sheet", "aria-labelledby": "card-title" } }}>
      {c && starting && <StartWork card={c} job={starting.job} first={starting.tool} starters={starters} onClose={() => setJob(null)} />}
      {c && !starting && (
        <>
          <span className="roost-card-top"><small>{[STAGES.find((s) => s.id === c.stage)!.name, c.place].filter(Boolean).join(" · ")}</small><Faces who={c.who} size={34} /></span>
          <h2 id="card-title" className="oh-display">{c.title}</h2>
          <State card={c} now={now} />
          {needs?.command && !needs.answered && <CommandAsk key={needs.command.ask ?? needs.command.text} command={needs.command} codex={needs.text.startsWith("Codex ")} />}
          {needs && !needs.answered && !chat && !needs.link && !needs.command?.ask && <p className="ask-why">Answer this on {mac.name}.{needs.command && " To answer from here, let your phones do that in Roost there, under Connections."}</p>}
          {c.note && <p className="roost-note">{c.note}</p>}
          {c.pulls.map((p) => (
            <div key={p.number} className="roost-pull">
              <b>Pull request {p.number}</b>
              {p.text !== needs?.text && <span>{p.text}</span>}
              <Proofs pull={p} />
            </div>
          ))}
          {chat && <Button className="wide" variant="contained" disableElevation onClick={() => (onClose(), onChat(chat))}>Answer in the chat</Button>}
          {could.map(({ job, tool }) => (
            <Button key={job} className="wide" variant={c.stage === "ideas" ? "outlined" : "contained"} disableElevation onClick={() => (tick(), setJob(job))}>
              Start {(starters.find((s) => s.id === tool) ?? starters[0]).name}{forJob[job]}…
            </Button>
          ))}
          {c.halt && <Halt card={c.id} who={c.halt} />}
          {c.movable && (
            <Button className="wide" variant={c.stage === "ideas" ? "contained" : "outlined"} disableElevation onClick={() => (tick(), link.ready(c.id, c.stage === "ideas"), onClose())}>
              {c.stage === "ideas" ? "Move to Ready" : "Back to Ideas"}
            </Button>
          )}
          {web?.startsWith("https://") && <Button className="wide" variant="outlined" onClick={() => visit(web)}>Open on GitHub</Button>}
          <Button className="wide" onClick={onClose}>Close</Button>
          {c.movable && <p className="ask-note">Ready says you want it next. Nothing starts by itself.</p>}
        </>
      )}
    </Drawer>
  );
}

/** Stops who Roost started, after a second tap. */
function Halt({ card, who }: { card: string; who: string }) {
  const link = useLink();
  const [sure, setSure] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const stop = async () => {
    setBusy(true);
    try {
      await link.halt(card);
      setError("");
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
    setSure(false);
  };
  return (
    <>
      {error && <p className="ask-why" role="alert">{error}</p>}
      {!sure
        ? <Button className="wide" variant="outlined" onClick={() => (tick(), setSure(true))}>Stop {who}…</Button>
        : (
          <div className="roost-halt" role="group" aria-label={`Stop ${who}?`}>
            <p>Stop {who}? What it did so far stays on your Mac.</p>
            <Button className="wide" variant="contained" disableElevation disabled={busy} onClick={() => void stop()}>{busy ? "Stopping…" : `Yes, stop ${who}`}</Button>
            <Button className="wide" variant="outlined" disabled={busy} onClick={() => setSure(false)}>Let it go on</Button>
          </div>
        )}
    </>
  );
}

/** A question can't be answered by a tap that was meant for something else. */
const READ_MS = 1000;

/** Whether a command is too long to take in at a glance. About 34 letters fit on a line. */
const tall = (command: string) => command.split("\n").reduce((n, l) => n + Math.max(1, Math.ceil(l.length / 34)), 0) > 12;

/** All of a command, and a yes or a no to this one question. Its key is the question, so a new one starts anew. */
function CommandAsk({ command: c, codex }: { command: Command; codex: boolean }) {
  const link = useLink();
  const [folded, setFolded] = useState(tall(c.text));
  const [ready, setReady] = useState(false);
  useEffect(() => {
    const timer = window.setTimeout(() => setReady(true), READ_MS);
    return () => clearTimeout(timer);
  }, []);
  const ask = c.ask;
  return (
    <>
      <div className="ask-detail" role="group" aria-label="The command" data-folded={folded || undefined}>
        <code className="selectable">{c.text}</code>
        {c.folder && <span>in {c.folder}</span>}
        {c.reason && <span>It says: {c.reason}</span>}
      </div>
      {c.outside && <p className="ask-why">{codex ? "It would run outside the copy that Codex is locked in." : "It would run outside Claude Code’s lock, so it can reach the rest of your Mac and the internet."}</p>}
      {folded && <Button className="wide" variant="contained" disableElevation onClick={() => setFolded(false)}>Show all</Button>}
      {ask && (
        <>
          {!folded && <HoldFeather yes="allow once" confirm={link.confirm} width={featherWidth()} onYes={() => link.command(ask, true)} />}
          <Button className="wide" variant="outlined" disabled={!ready} onClick={() => link.command(ask, false)}>No</Button>
          <p className="ask-note">{folded ? "Show all of it to allow it." : codex ? "After a no, Codex stops and waits for you." : "“Always allow” can only be set on your Mac."}</p>
        </>
      )}
    </>
  );
}
