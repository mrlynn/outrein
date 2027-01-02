import { useState } from "react";
import { Button, ButtonBase } from "@mui/material";
import ExpandMoreRounded from "@mui/icons-material/ExpandMoreRounded";
import type { PipState } from "../../../src/art/pip/Pip";
import { RoostBranch } from "../../../src/art/RoostBranch";
import { Feather } from "../art/Feather";
import { Land } from "../art/Land";
import type { Ask } from "../link/link";
import { useLink, useMac } from "../link/LinkContext";
import { answersAloud, mouth } from "../voice/mouth";
import { Bird } from "./Bird";
import { Composer } from "./Composer";
import { Faces, roostLine } from "./RoostScreen";
import { MacSheet } from "./MacSheet";
import { WhoSheet } from "./WhoSheet";

function hello(hour: number) {
  return hour < 5 ? "Still up" : hour < 12 ? "Good morning" : hour < 18 ? "Good afternoon" : "Good evening";
}

/** The first screen: the land, Pip, what needs you, what is running, and the last few chats. */
export function Perch({ onAsk, onChat, onRoost }: { onAsk: (ask: Ask) => void; onChat: (id: string) => void; onRoost: () => void }) {
  const link = useLink();
  const { mac, asks, jobs, chats, choices, who, glance } = useMac();
  const [choosing, setChoosing] = useState(false);
  const name = who.assistant?.name ?? "Pip";
  const [typing, setTyping] = useState(false);
  const [about, setAbout] = useState(false);
  const ask = asks[0];
  const away = !mac.awake && !mac.looking;
  const notes = chats.flatMap((c) => c.entries).filter((e) => e.from === "person" && e.waiting).length;
  const mood: PipState = away ? "dreaming" : typing || ask ? "listening" : jobs.length ? "working" : "idle";
  const hour = Number(new URLSearchParams(location.search).get("hour") ?? new Date().getHours());

  return (
    <main className="screen perch">
      <div className="scroll">
        <Land at={away ? "lighthouse" : "windmill"} time={away ? "night" : undefined} busy={jobs.length > 0} />
        <header className="perch-hello">
          <h1 className="oh-display">{away ? "Your Mac isn’t answering" : hello(hour)}</h1>
          <p>
            {away
              ? notes ? `${notes === 1 ? "Your note is" : `Your ${notes} notes are`} safe here. Pip gets ${notes === 1 ? "it" : "them"} when your Mac is back.` : mac.tailscale ? "If you’re out, turn on Tailscale. If not, your Mac may be asleep." : "It may be asleep, or on another network. Leave Pip a note for later."
              : !mac.awake ? "Looking for your Mac."
              : ask ? (asks.length > 1 ? `${asks.length} things are waiting for you.` : "One thing is waiting for you.") : jobs.length ? "Nothing needs you. Pip is busy." : "All quiet on the Mac."}
          </p>
        </header>

        <section className={`branch${ask ? " has-ask" : ""}`} aria-label={ask ? "Needs you" : "Pip"}>
          <span className="branch-pip"><Bird who={ask ? null : who.assistant} size={112} state={mood} /></span>
          {asks.map((a) => (
            <ButtonBase key={a.id} className="ask-card" onClick={() => onAsk(a)}>
              <span className="ask-card-words">
                <small>{a.macOnly ? "Waits on your Mac" : "Needs you"}</small>
                <b className="oh-display">{a.title}</b>
                <code>{a.detail}</code>
              </span>
            </ButtonBase>
          ))}
        </section>

        {glance && (
          <ButtonBase className="roost-door" data-needs={glance.waiting.length > 0 || undefined} onClick={onRoost}>
            <span className="row-words"><b className="oh-display">Roost</b><span>{roostLine(glance)}</span></span>
            <Faces who={[...new Set([...glance.waiting, ...glance.working])].map((app) => ({ name: app, app, look: null, icon: null }))} size={34} />
            <RoostBranch y={0} />
          </ButtonBase>
        )}

        {jobs.length > 0 && (
          <section className="list" aria-labelledby="running">
            <h2 id="running">Running now</h2>
            {jobs.map((job, i) => (
              <ButtonBase key={job.id} className="row job" disabled={!job.chatId} onClick={() => job.chatId && onChat(job.chatId)}>
                <span className="row-words"><b>{job.title}</b><span>{job.status}</span></span>
                {job.done == null
                  ? <span className="ruffle"><Feather width={92} seed={11 + i} /></span>
                  : <Feather width={92} seed={11 + i} ink={0.17 + job.done * 0.83} label={`${Math.round(job.done * 100)}% done`} />}
              </ButtonBase>
            ))}
          </section>
        )}

        {chats.length > 0 && <section className="list" aria-labelledby="recent">
          <h2 id="recent">Recent chats</h2>
          {chats.map((chat) => (
            <ButtonBase key={chat.id} className="row" onClick={() => onChat(chat.id)}>
              <span className="row-words"><b>{chat.title}</b></span>
              <time>{chat.when}</time>
            </ButtonBase>
          ))}
        </section>}
        <footer className="perch-mac">
          <Button onClick={() => setAbout(true)}>{mac.name}</Button>
        </footer>
      </div>
      <MacSheet open={about} onClose={() => setAbout(false)} />
      {choices && (
        <ButtonBase className="who" onClick={() => setChoosing(true)} aria-label={`${name} answers. Change`}>
          <b>{name}</b> with {who.model?.name ?? who.assistant?.model ?? (choices.usual || "the usual model")}
          <ExpandMoreRounded aria-hidden />
        </ButtonBase>
      )}
      <WhoSheet open={choosing} who={who} onClose={() => setChoosing(false)} />
      <Composer
        placeholder={!away ? `Ask ${name}` : `Leave ${name} a note`}
        onTyping={setTyping}
        onSend={(text, files, spoken) => {
          const id = link.send(null, text, files);
          if (spoken && !away && answersAloud()) mouth.expect(id);
          if (!away) onChat(id);
        }}
      />
    </main>
  );
}
