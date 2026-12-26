import { useState } from "react";
import { ButtonBase } from "@mui/material";
import { Pip, type PipState } from "../../../src/art/pip/Pip";
import { Feather } from "../art/Feather";
import { Land } from "../art/Land";
import type { Ask } from "../link/link";
import { useLink, useMac } from "../link/LinkContext";
import { Composer } from "./Composer";

function hello(hour: number, name: string) {
  const part = hour < 5 ? "Still up" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";
  return `${part}, ${name}`;
}

/** The first screen: the land, Pip, what needs you, what is running, and the last few chats. */
export function Perch({ onAsk, onChat }: { onAsk: (ask: Ask) => void; onChat: (id: string) => void }) {
  const link = useLink();
  const { mac, person, asks, jobs, chats } = useMac();
  const [typing, setTyping] = useState(false);
  const ask = asks[0];
  const notes = chats.flatMap((c) => c.entries).filter((e) => e.from === "person" && e.waiting).length;
  const mood: PipState = !mac.awake ? "dreaming" : typing || ask ? "listening" : jobs.length ? "working" : "idle";
  const hour = Number(new URLSearchParams(location.search).get("hour") ?? new Date().getHours());

  return (
    <main className="screen perch">
      <div className="scroll">
        <Land at={mac.awake ? "windmill" : "lighthouse"} time={mac.awake ? undefined : "night"} busy={jobs.length > 0} />
        <header className="perch-hello">
          <h1 className="oh-display">{mac.awake ? hello(hour, person) : "Your Mac is asleep"}</h1>
          <p>
            {!mac.awake
              ? notes ? `${notes === 1 ? "Your note is" : `Your ${notes} notes are`} safe here. Pip gets ${notes === 1 ? "it" : "them"} when the Mac wakes.` : "Leave Pip a note. It will be read when the Mac wakes."
              : ask ? "One thing is waiting for you." : jobs.length ? "Nothing needs you. Pip is busy." : "All quiet on the Mac."}
          </p>
        </header>

        <section className={`branch${ask ? " has-ask" : ""}`} aria-label={ask ? "Needs you" : "Pip"}>
          <span className="branch-pip"><Pip size={112} state={mood} /></span>
          {ask ? (
            <ButtonBase className="ask-card" onClick={() => onAsk(ask)}>
              <span className="ask-card-words">
                <small>Needs you</small>
                <b className="oh-display">{ask.title}</b>
                <code>{ask.detail}</code>
              </span>
            </ButtonBase>
          ) : (
            <span className="branch-line" />
          )}
        </section>

        {jobs.length > 0 && (
          <section className="list" aria-labelledby="running">
            <h2 id="running">Running now</h2>
            {jobs.map((job, i) => (
              <ButtonBase key={job.id} className="row job" disabled={!job.chatId} onClick={() => job.chatId && onChat(job.chatId)}>
                <span className="row-words"><b>{job.title}</b><span>{job.status}</span></span>
                {job.done === undefined
                  ? <span className="ruffle"><Feather width={92} seed={11 + i} /></span>
                  : <Feather width={92} seed={11 + i} ink={0.17 + job.done * 0.83} label={`${Math.round(job.done * 100)}% done`} />}
              </ButtonBase>
            ))}
          </section>
        )}

        <section className="list" aria-labelledby="recent">
          <h2 id="recent">Recent chats</h2>
          {chats.map((chat) => (
            <ButtonBase key={chat.id} className="row" onClick={() => onChat(chat.id)}>
              <span className="row-words"><b>{chat.title}</b></span>
              <time>{chat.when}</time>
            </ButtonBase>
          ))}
        </section>
      </div>
      <Composer
        placeholder={mac.awake ? "Ask Pip" : "Leave Pip a note"}
        onTyping={setTyping}
        onSend={(text) => {
          const id = link.send(null, text);
          if (mac.awake) onChat(id);
        }}
      />
    </main>
  );
}
