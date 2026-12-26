import { useEffect, useRef, useState } from "react";
import { ButtonBase, IconButton } from "@mui/material";
import ArrowBackRounded from "@mui/icons-material/ArrowBackIosNewRounded";
import { Pip, type PipState } from "../../../src/art/pip/Pip";
import { Feather } from "../art/Feather";
import type { Ask, Entry, Step } from "../link/link";
import { useLink, useMac } from "../link/LinkContext";
import { Composer } from "./Composer";

export function ChatScreen({ id, onBack, onAsk }: { id: string; onBack: () => void; onAsk: (ask: Ask) => void }) {
  const link = useLink();
  const { chats, asks, mac } = useMac();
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

  const size = chat?.entries.map((e) => (e.from === "work" ? e.steps.length : e.text.length)).join();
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

  if (!chat) return null;
  const last = chat.entries[chat.entries.length - 1];
  const writing = last.from === "pip" && last.writing;
  const running = last.from === "work" ? last.steps.find((s) => s.state === "running") : undefined;
  const mood: PipState = !mac.awake ? "dreaming" : cheer ? "done" : ask || typing ? "listening" : writing ? "working" : busy ? "thinking" : "idle";
  const status = !mac.awake ? "Asleep until your Mac wakes" : ask ? "Pip is waiting for you" : running ? "Running the tests on your Mac" : writing ? "" : busy ? "Thinking it over" : "";

  return (
    <main className="screen chat">
      <header className="chat-bar">
        <IconButton onClick={onBack} aria-label="Back"><ArrowBackRounded /></IconButton>
        <div>
          <h1 className="oh-display">{chat.title}</h1>
          <p>{chat.model} on your {mac.name}</p>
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
          {chat.entries.map((e) => <EntryView key={e.id} entry={e} />)}
        </div>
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
          <Pip size={84} state={mood} id="chat" />
          <span>{status}</span>
        </div>
      </div>
      <Composer
        placeholder={mac.awake ? "Reply to Pip" : "Leave Pip a note"}
        busy={busy && !ask}
        onStop={() => link.stop(id)}
        onTyping={setTyping}
        onSend={(text) => {
          stuck.current = true;
          setSent((n) => n + 1);
          link.send(id, text);
        }}
      />
      {sent > 0 && <span key={sent} className="sent-feather" aria-hidden><Feather width={110} seed={sent + 6} /></span>}
    </main>
  );
}

function EntryView({ entry }: { entry: Entry }) {
  if (entry.from === "person")
    return (
      <div className="said">
        <p className="selectable">{entry.text}</p>
        {entry.waiting && <span>Waiting for your Mac</span>}
      </div>
    );
  if (entry.from === "work") return <Work title={entry.title} steps={entry.steps} />;
  return (
    <div className="answer selectable" aria-busy={entry.writing}>
      {entry.text.split("\n\n").map((p, i) => <p key={i}>{p}</p>)}
    </div>
  );
}

/** What Pip did, as a feather: each step is one more barb on the shaft. */
function Work({ title, steps }: { title: string; steps: Step[] }) {
  const open0 = steps.some((s) => s.state === "waiting" || s.state === "running");
  const [open, setOpen] = useState(open0);
  return (
    <div className="work">
      <ButtonBase onClick={() => setOpen(!open)} aria-expanded={open}>
        <Feather width={44} seed={4} />
        <span>{title}, {steps.length} steps</span>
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
              {s.state !== "done" && <em>{s.state === "waiting" ? "waiting" : s.state === "running" ? "running" : "denied"}</em>}
            </li>
          ))}
        </ol>
      )}
    </div>
  );
}
