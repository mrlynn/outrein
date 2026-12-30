import { useEffect, useRef, useState } from "react";
import { ButtonBase, IconButton } from "@mui/material";
import ArrowBackRounded from "@mui/icons-material/ArrowBackIosNewRounded";
import ExpandMoreRounded from "@mui/icons-material/ExpandMoreRounded";
import StopRounded from "@mui/icons-material/StopRounded";
import VolumeUpRounded from "@mui/icons-material/VolumeUpRounded";
import type { PipState } from "../../../src/art/pip/Pip";
import { Feather } from "../art/Feather";
import type { Ask, Entry, Step } from "../link/link";
import { useLink, useMac } from "../link/LinkContext";
import { voice } from "../voice/core";
import { answerSoFar, answersAloud, mouth, pickedVoice, useReading, voiceFor } from "../voice/mouth";
import { Bird } from "./Bird";
import { Composer } from "./Composer";
import { Files } from "./Files";
import { WhoSheet } from "./WhoSheet";
import { Words } from "./Words";

export function ChatScreen({ id, onBack, onAsk }: { id: string; onBack: () => void; onAsk: (ask: Ask) => void }) {
  const link = useLink();
  const { chats, asks, mac, choices } = useMac();
  const [choosing, setChoosing] = useState(false);
  const chat = chats.find((c) => c.id === id);
  const ask = asks.find((a) => a.chatId === id);
  const [typing, setTyping] = useState(false);
  const [sent, setSent] = useState(0);
  const scroll = useRef<HTMLDivElement>(null);
  const stuck = useRef(true);
  const busy = !!chat?.busy;
  // Pip spreads her wings for a moment when the work ends.
  const [cheer, setCheer] = useState(false);
  const was = useRef(busy);
  useEffect(() => {
    if (was.current && !busy) {
      setCheer(true);
      const t = window.setTimeout(() => setCheer(false), 2200);
      was.current = busy;
      return () => clearTimeout(t);
    }
    was.current = busy;
  }, [busy]);

  const size = chat?.entries.map((e) => (e.from === "work" ? e.steps.length + 1 : e.text.length + (e.from === "person" && e.files ? 1 : 0))).join();
  useEffect(() => {
    const el = scroll.current;
    if (el && stuck.current) el.scrollTop = el.scrollHeight;
  }, [size, cheer]);
  useEffect(() => {
    const el = scroll.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(() => {
      if (stuck.current) el.scrollTop = el.scrollHeight;
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    link.open(id);
    return () => link.open(null);
  }, [link, id]);

  const reading = useReading();
  const [canSpeak, setCanSpeak] = useState(false);
  useEffect(() => {
    let here = true;
    voice.can().then((yes) => here && setCanSpeak(yes), () => {});
    return () => void (here = false);
  }, []);
  const by = voiceFor(mac.awake ? (choices?.voices ?? []) : [], pickedVoice());
  // The answer to a question that was asked aloud.
  const entries = chat?.entries;
  useEffect(() => {
    if (entries && mouth.expects(id)) mouth.feed(id, answerSoFar(entries), !busy, by);
  }, [id, entries, busy, by]);
  useEffect(() => {
    if (ask) mouth.aside(id, "I need your yes for this one.", by);
    // Once for each question.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, ask?.id]);
  // Going away ends it.
  useEffect(() => () => mouth.stop(), [id]);

  // Not read yet, or gone from the Mac.
  if (!chat)
    return (
      <main className="screen chat">
        <header className="chat-bar">
          <IconButton onClick={onBack} aria-label="Back"><ArrowBackRounded /></IconButton>
        </header>
      </main>
    );
  const who = chat.who?.assistant;
  const name = who?.name ?? "Pip";
  const model = chat.who?.model?.name ?? ((chat.fresh && who?.model) || chat.madeBy || `On ${mac.name}`);
  const last = chat.entries[chat.entries.length - 1];
  const writing = last?.from === "pip" && last.writing;
  const mood: PipState = !mac.awake && !mac.looking ? "dreaming" : cheer ? "done" : ask || typing ? "listening" : writing ? "working" : busy ? "thinking" : "idle";
  const status = !mac.awake ? (mac.looking ? "Looking for your Mac" : "Asleep until your Mac is back") : ask ? `${name} is waiting for you` : reading ? (reading.getting ? "Getting ready to read" : "Reading to you") : writing ? "" : busy ? chat.status || "Thinking it over" : "";

  return (
    <main className="screen chat">
      <header className="chat-bar">
        <IconButton onClick={onBack} aria-label="Back"><ArrowBackRounded /></IconButton>
        <div>
          <h1 className="oh-display">{chat.title}</h1>
          {choices
            ? <ButtonBase className="who" onClick={() => setChoosing(true)} aria-label={`${name} answers. Change`}><span>{who ? `${name}, ${model}` : model}</span><ExpandMoreRounded aria-hidden /></ButtonBase>
            : <p>{model}</p>}
        </div>
      </header>
      <div
        className="scroll"
        ref={scroll}
        onScroll={(e) => {
          const el = e.currentTarget;
          stuck.current = el.scrollHeight - el.scrollTop - el.clientHeight < 60;
        }}
      >
        <div className="entries" role="log">
          {chat.entries.map((e, i) => (
            <EntryView
              key={e.id}
              entry={e}
              reading={reading?.id === e.id}
              onRead={canSpeak && !busy && endsTurn(chat.entries, i) ? () => (reading?.id === e.id ? mouth.stop() : e.from === "pip" && mouth.read(e.id, e.text, by)) : undefined}
            />
          ))}
        </div>
        {chat.missing && !mac.looking && (
          <p className="note missing">This chat isn’t on your phone, which keeps only the latest ones. It opens when your Mac is back.</p>
        )}
        {ask && (
          <ButtonBase className="ask-card in-chat" onClick={() => onAsk(ask)}>
            <span className="ask-card-words">
              <small>Needs you</small>
              <b className="oh-display">{ask.title}</b>
              <code>{ask.detail}</code>
            </span>
          </ButtonBase>
        )}
        <div className="chat-pip" role="status">
          <Bird who={who} size={84} state={mood} id="chat" />
          <span>{status}</span>
          {reading?.id === id && <ButtonBase className="hush" onClick={() => mouth.stop()}><StopRounded aria-hidden />Stop reading</ButtonBase>}
        </div>
      </div>
      <WhoSheet open={choosing} chat={chat} who={chat.who ?? { assistant: null, model: null }} onClose={() => setChoosing(false)} />
      <Composer
        placeholder={mac.awake || mac.looking ? `Reply to ${name}` : `Leave ${name} a note`}
        busy={busy}
        onStop={() => link.stop(id)}
        onTyping={setTyping}
        onSend={(text, files, spoken) => {
          stuck.current = true;
          setSent((n) => n + 1);
          link.send(id, text, files);
          if (spoken && mac.awake && answersAloud()) mouth.expect(id);
          else mouth.stop();
        }}
      />
      {sent > 0 && <span key={sent} className="sent-feather" aria-hidden><Feather width={110} seed={sent + 6} /></span>}
    </main>
  );
}

const WAITS = { mac: "Waiting for your Mac", pip: "Pip reads this next", update: "Waiting for a newer Outrein on your Mac", sending: "Sending" };

/** Pip's last words before the person's next. */
const endsTurn = (all: Entry[], i: number) => all[i].from === "pip" && (i === all.length - 1 || all[i + 1].from === "person");

function EntryView({ entry, reading, onRead }: { entry: Entry; reading: boolean; onRead?: () => void }) {
  const link = useLink();
  if (entry.from === "person")
    return (
      <div className="said">
        {!!entry.files?.length && <Files files={entry.files} />}
        {entry.text && <p className="selectable">{entry.text}</p>}
        {entry.waiting && <small>{WAITS[entry.waiting]}</small>}
        {entry.trouble && <small role="alert">Not sent. {entry.trouble}</small>}
        {entry.trouble && <ButtonBase className="retry" onClick={() => link.retry(entry.id)}>Try again</ButtonBase>}
      </div>
    );
  if (entry.from === "work") return <Work steps={entry.steps} />;
  if (entry.from === "note") return <p className="note selectable">{entry.text}</p>;
  return (
    <div className="answer selectable" aria-busy={entry.writing}>
      <Words text={entry.text} />
      {onRead && (
        <ButtonBase className="read" onClick={onRead}>
          {reading ? <StopRounded aria-hidden /> : <VolumeUpRounded aria-hidden />}
          {reading ? "Stop reading" : "Read aloud"}
        </ButtonBase>
      )}
    </div>
  );
}

/** What Pip did, as a feather: each step is one more barb on the shaft. */
function Work({ steps }: { steps: Step[] }) {
  const open0 = steps.some((s) => s.state === "waiting" || s.state === "running");
  const [open, setOpen] = useState(open0);
  return (
    <div className="work">
      <ButtonBase onClick={() => setOpen(!open)} aria-expanded={open}>
        <Feather width={44} seed={4} />
        <span>{open0 ? "Working" : "Worked"} through {steps.length === 1 ? "1 step" : `${steps.length} steps`}</span>
      </ButtonBase>
      {open && (
        <ol>
          {steps.map((s) => (
            <li key={s.id} data-state={s.state}>
              <svg aria-hidden width="26" height="40" viewBox="0 0 26 40" fill="none" stroke="currentColor" strokeLinecap="round">
                <path d="M7 0V40" strokeWidth="1.6" />
                <path className="barbs" d="M7 27Q11 19 24 15M7 30Q12 22 25 18.5M7 33Q13 25 25.500 22M7 36Q14 28 24 26" strokeWidth="1.1" />
              </svg>
              <span>{s.text}</span>
              {s.state !== "done" && <em>{s.state === "failed" ? "didn’t work" : s.state}</em>}
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
