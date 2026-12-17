import { isTauri } from "@tauri-apps/api/core";
import { SynthesisIdeas } from "../components/SynthesisIdeas";
import { NewsNotables } from "./NewsNotables";
import { useRef, useState } from "react";
import { Button, Dialog, DialogContent } from "@mui/material";
import { Panorama } from "../art/Panorama";
import { Pip } from "../art/pip/Pip";
import { Hamlet } from "./Hamlet";
import { Delivery } from "./Delivery";
import { dayKey, type Desk, type Paper } from "./edition";
import "./chronicle.css";

function stamp(value: string) {
  return new Date(value).toLocaleString(undefined,{month:"short",day:"numeric",hour:"numeric",minute:"2-digit"});
}
export function Chronicle({ desk, paper, date }: {desk:Desk; paper:Paper; date:Date}) {
  const [open, show] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const {night, chats, work, lots} = paper;
  const day = date.toLocaleDateString(undefined,{weekday:"long",month:"long",day:"numeric",year:"numeric"});
  function visit(go: () => void) { show(false); go(); }
  return <>
    <button ref={button} type="button" className="edition-link" onClick={() => show(true)} aria-label="Read the Morning Edition of The Outrein Chronicle">
      <svg width="24" height="21" viewBox="0 0 24 21" fill="none" stroke="currentColor" aria-hidden>
        <path d="M5 2H22V17Q22 19 20 19H4Q2 19 2 17V6H5V17M8 5H19M8 8H19M8 11H12V16H8ZM14 11H19M14 14H19M14 16H19"/>
      </svg>
      <span>The Outrein Chronicle</span><small>Morning Edition</small>
    </button>
    <Delivery day={dayKey(date)} target={button}/>
    <Dialog open={open} onClose={() => show(false)} maxWidth="md" fullWidth aria-labelledby="paper-title">
      <DialogContent sx={{p:0}}>
        <article className="chronicle">
          <header><small>Morning Edition</small><Button onClick={() => show(false)}>Done</Button></header>
          <h2 id="paper-title">The Outrein Chronicle</h2>
          <div className="paper-date">{day}</div>
          <Panorama time="dawn" at="village" reveal={false} drift={3} foreground={period => <Hamlet lots={lots} period={period} />} />
          <div className="paper-columns">
            <section>
              <small>Dream Journal</small>
              {night ? <>
                <h3>From the night desk</h3>
                <time>{stamp(night.endedAt!)}</time>
                <p>{night.summary.trim() || "The latest Dream Journal entry is ready."}</p>
                <button onClick={() => visit(() => desk.journal(night.id))}>Read the entry{night.pending ? ` · ${night.pending} to review` : ""} ↗</button>
              </> : <>
                <h3>A quiet night</h3>
                <p>No completed Dream Journal entry since yesterday evening. The next time Outrein sleeps, look here for what it found.</p>
              </>}
              <hr/>
              <small>From the workshop</small>
              {work.length ? work.map(t => <button key={t.id} onClick={() => visit(() => desk.project(t.projectId))}>
                <time>{t.state === "review" ? "Ready for review" : t.state === "working" ? "In progress" : "Completed"} · {stamp(t.updatedAt)}</time>
                {t.title} ↗
              </button>) : <p>No work in progress or awaiting review, and no completions since yesterday evening.</p>}
            </section>
            <section>
              <small>Pick up a thread</small>
              {chats.length ? chats.map(c => <button key={c.id} onClick={() => visit(() => desk.chat(c.id))}>
                <time>{stamp(c.updatedAt)}</time>{c.title || "Untitled chat"} ↗
              </button>) : <p>Your recent conversations will appear here.</p>}
              <hr/>
              <small>Notes on the landscape</small>
              <p>Home shows up to six project cottages, giving busy ones priority. Project chats grow firs. Finished work widens the roof. A lit window means an agent is working.</p>
              {lots.map(p => <button key={p.id} onClick={() => visit(() => desk.project(p.id))}>
                {p.name} ↗<time>{p.count} {p.count === 1 ? "chat" : "chats"} · {p.done} finished{p.lit ? " · Lights on" : ""}</time>
              </button>)}
            </section>
          </div>
          {open && <SynthesisIdeas onOpenProject={id => visit(() => desk.project(id))} compact preview={!isTauri()} onOpenChat={id => visit(() => desk.chat(id))} onOpenNight={id => visit(() => desk.journal(id))} />}
          {open && <NewsNotables projects={desk.projects} />}
          <footer><Pip state="thinking" size={54}/><div><small>Today’s experiment</small>
            <p>{["Ask two models the same question. Where do their assumptions first diverge?", "Ask an agent to list what it would check before changing a single file.", "Revisit a decision from your last chat. What evidence would change your mind?", "Give a small model a task you usually save for a large one. Compare the results."][date.getDate()%4]}</p>
          </div></footer>
        </article>
      </DialogContent>
    </Dialog>
  </>;
}
