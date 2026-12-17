import { useState } from "react";
import { Panorama } from "./Panorama";
import { Pip } from "./pip/Pip";
import "./story.css";

const plates = [
  ["Dawn", "fields", "The fields", "dawn"],
  ["Day", "windmill", "The mill", "day"],
  ["Dusk", "village", "The village", "dusk"],
  ["Night", "lighthouse", "The lighthouse", "night"],
] as const;

export function OutreinStory({ source, desktop = false }: { source: string; desktop?: boolean }) {
  const [scene, choose] = useState(1);
  const [time, place, caption, hour] = plates[scene];
  return (
    <article className="oh-story" aria-labelledby="story-title">
      <header>
        <div>
          <small>About Outrein</small>
          <h1 id="story-title">Who holds<br />the <em>reins?</em></h1>
          <p>A letter from Michael Lynn, creator of Outrein</p>
        </div>
        <div className="story-pen" role="img" aria-label="Pip, perched on a fountain pen, watches a bee as the ink branches into a fern and a circuit." />
      </header>

      <section>
        <p className="story-lead">I started building Outrein because I wanted to know what happened between the moment I pressed Return and the moment an AI agent said, <em>“Done.”</em></p>
        <p>An agent can do more than answer a question. Give it a job and it can read your notes, run a test, or edit a file. The part of the software that puts those tools within the model’s reach is called a <em>harness</em>. That’s the part I wanted to understand.</p>
        <p>Which files did it read? Why did it choose that tool? What would happen if I gave a much smaller model the same job? I wanted to be able to take the whole thing apart, change one piece, and run it again.</p>
        <p>Somewhere along the way, the question changed. <em>Who else gets to do that?</em></p>
        <h2>The right to look inside</h2>
        <p>A developer tracking down a bug and a researcher sorting through a hundred interviews have something in common. Both know things about the work that the model doesn’t. Both deserve a say in how the work gets done.</p>
        <p>That’s what I hear in the name <em>Outrein</em>. You can give an agent room to run and still hold the reins. You choose the model. You decide what it can touch. You can stop it, examine its work, and change course.</p>
        <p>I want developers and knowledge workers to have access to that kind of agency on their own terms. Outrein is a free, open-source platform. With a Mac and a local model, you can put an agent to work without a subscription or a company budget. If you’re curious about the harness itself, <a href={source}>the source is yours to explore</a>.</p>
      </section>

      <figure>
        <Panorama at={place} time={hour} reveal={false} label={caption + (time === "Day" ? " by day" : " at " + hour)} />
        <figcaption>
          <small aria-live="polite">Plate 0{scene+1}　·　{caption}</small>
          <div role="group" aria-label="Change the light and landscape">
            {plates.map(([name], i) => <button key={name} type="button" aria-pressed={scene === i} onClick={() => choose(i)}>{name}</button>)}
          </div>
        </figcaption>
      </figure>

      <section>
        <h2>Why carve a windmill?</h2>
        <p>I could have put a progress bar there.</p>
        <p>Instead, while an agent works, the sails of a little windmill turn a bit faster. When the day is over, Pip tucks her beak into her feathers. I care about the angle of that little bird’s head as much as I care about what happens when you press Return.</p>
        <p>We spend so much of our lives inside software. I want art woven into the firmament of the technology we use every day. Even the few seconds you spend waiting for a reply are seconds of your life. I’d like to give you something beautiful to look at while they pass.</p>
        <blockquote>What would we build if we treated every tool as a place someone had to spend part of their day?</blockquote>
        <h2>A movement you can shape</h2>
        <p>I want a world where the people who use these tools have a hand in making them. That’s the movement I hope Outrein can help grow.</p>
        <p>One way to join is to change the code. Another is to tell me about the exact moment you lost trust in an answer, or the task you wish you could hand off but still do yourself. That’s often where the next good idea starts.</p>
        <p>If you have feedback, an idea for a collaboration, or a sketch of something you’d love to see here, I’d like to hear from you.</p>
        <address>Michael Lynn</address>
        <a className="story-contact" href="https://mlynn.org">Visit my portfolio and get in touch at mlynn.org ↗</a>
      </section>

      <details>
        <summary><Pip preview="illustrated" state="listening" size={62} /><span>A postscript from Pip</span></summary>
        <p>That bee by the fountain pen? I’ve been trying to catch it.</p>
        <p>{desktop ? "Close this letter and click" : "In the Mac app, click"} outside the message box. Remember the old Konami code? Two flights up, two down, then left and right twice. The last two letters are the first two of the alphabet, backwards.</p>
      </details>
    </article>
  );
}
