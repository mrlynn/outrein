// Design mockups for docs/plan-listen.md. None of this is built yet.
// The window, sidebar, colours and Pip are the app's own preview; the meeting
// parts are drawn over it. Run `npm run dev` first, then:
//   node docs/listen/mockups.mjs
// It writes PNGs; the plan uses WebP copies of them.
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
const { chromium } = createRequire(import.meta.url)("playwright");

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const base = process.env.OUTREIN_PREVIEW ?? "http://localhost:1420";
const png = (p) => "data:image/png;base64," + readFileSync(join(root, p)).toString("base64");

const pip = (state, size) => `<span class="pip engraved-${state}" style="width:${size}px;height:${size}px;display:inline-block;flex:none"></span>`;
const svg = (d, s = 18) => `<svg width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" style="flex:none">${d}</svg>`;
const wave = '<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10.5v3"/>';
const pause = '<path d="M9 6v12M15 6v12"/>';
const stop = '<rect x="7" y="7" width="10" height="10" rx="1.5" fill="currentColor"/>';
const play = '<path d="M8 5.5v13l10-6.5z" fill="currentColor"/>';
const close = '<path d="M7 7l10 10M17 7 7 17"/>';
const copy = '<rect x="8" y="8" width="11" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H7a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h1"/>';
const chev = '<path d="m7 10 5 5 5-5"/>';
const bars = (n, seed) => `<span class="bars">${Array.from({ length: n }, (_, i) => `<i style="height:${4 + Math.abs(Math.sin(i * 1.7 + seed) * 12)}px"></i>`).join("")}</span>`;

const CSS = `
.mk{font-family:Inter,var(--oh-font-ui);color:var(--oh-label);font-size:15px;line-height:1.5}
.mk *{box-sizing:border-box}
.mk p,.mk h1,.mk h2{margin:0}
.mk h1{font-family:var(--oh-font-display);font-weight:500;font-size:32px;line-height:1.15}
.mk h2{font-size:13px;font-weight:600;color:var(--oh-label-2);margin:20px 0 6px}
.mk .sub{color:var(--oh-label-2);font-size:13px}
.mk .btn{display:inline-flex;align-items:center;gap:6px;height:30px;padding:0 12px;border-radius:10px;font-size:14px;font-weight:500;background:var(--oh-fill-2);color:var(--oh-label);white-space:nowrap}
.mk .btn.go{background:var(--oh-accent);color:var(--oh-on-accent)}
.mk .chip{font-size:12.5px;font-weight:500;color:var(--oh-accent);background:var(--oh-fill-2);border-radius:6px;padding:1px 6px;font-variant-numeric:tabular-nums;white-space:nowrap}
.mk .bars{display:inline-flex;align-items:center;gap:2px;height:18px;color:var(--oh-lamp-mark)}
.mk .bars i{width:2.5px;border-radius:2px;background:currentColor}
.mk .row{display:flex;align-items:center;gap:10px}
.mk .live{color:var(--oh-lamp);font-weight:600;font-size:13px;font-variant-numeric:tabular-nums}
.mk .dot{width:8px;height:8px;border-radius:50%;background:var(--oh-lamp-mark);flex:none}
.mk .line{display:grid;grid-template-columns:44px 1fr;gap:10px;margin-bottom:14px}
.mk .line time{color:var(--oh-label-3);font-size:12.5px;padding-top:2px;font-variant-numeric:tabular-nums}
.mk .who{font-size:13px;font-weight:600;color:var(--oh-label-2)}
.mk .who.you{color:var(--oh-accent)}
.mk .unsure{text-decoration:underline;text-decoration-thickness:3px;text-underline-offset:3px;text-decoration-color:var(--oh-label-3)}
.mk .now{color:var(--oh-label-2)}
.mk .composer{background:var(--oh-elevated);border-radius:16px;box-shadow:var(--oh-shadow-card);padding:12px 14px}
.mk .ph{color:var(--oh-label-3)}
.mk .box{width:16px;height:16px;border:1.5px solid var(--oh-label-3);border-radius:5px;flex:none;margin-top:3px}
.mk .todo{display:flex;gap:10px;margin:7px 0}
.mk .card{background:var(--oh-elevated);border-radius:16px;box-shadow:var(--oh-shadow-card)}
.mk .bubble{align-self:flex-end;background:var(--oh-elevated);border-radius:16px;box-shadow:var(--oh-shadow-card);padding:8px 14px;max-width:85%}
.mk .note{border-left:2px solid var(--oh-accent);padding:1px 0 1px 12px;margin:0 0 12px}
`;

const line = (t, who, text, cls = "") => `<div class="line"><time>${t}</time><div><div class="who ${who === "You" ? "you" : ""}">${who}</div><div class="${cls}">${text}</div></div></div>`;

const paneHead = (title, right) => `<div class="row" style="height:56px;padding:0 16px;border-bottom:1px solid var(--oh-separator)">
  ${svg(wave)}<b style="font-weight:600">${title}</b><span style="flex:1"></span>${right}</div>`;

/** While the call runs: your notes on the left, the words arriving on the right. */
const live = {
  left: `<div class="mk" style="height:100%;display:flex;flex-direction:column;padding:28px 24px 20px">
    <h1>Launch planning</h1>
    <div class="row" style="margin-top:10px"><span class="dot"></span><span class="live">Listening 24:10</span><span class="sub">Zoom and your microphone</span></div>
    <div style="flex:1;overflow:hidden;display:flex;flex-direction:column;padding-top:26px">
      <div class="note"><span class="chip">08:32</span> Ask Dana about the signing cost</div>
      <div class="note"><span class="chip">15:04</span> Beta list lives in the shared sheet</div>
      <div class="bubble" style="margin-top:14px">What date did we land on for the beta?</div>
      <div style="margin-top:16px"><div class="who">qwen4</div>
        <p style="font-size:17px;margin-top:3px">January 20. It was January 13 first, then they moved it a week for notarization. <span class="chip">12:41</span> <span class="chip">19:26</span></p></div>
      <div style="margin-top:12px">${pip("listening", 32)}</div>
    </div>
    <div class="composer"><div class="ph">Write a note, or ask about the call so far</div>
      <div class="row" style="margin-top:14px"><span class="btn go">Note</span><span class="btn">Ask</span><span style="flex:1"></span><span class="sub">qwen4</span></div></div>
  </div>`,
  right: `<div class="mk" style="height:100%;display:flex;flex-direction:column">
    ${paneHead("Transcript", `<span class="btn">${svg(pause, 16)}Pause</span><span class="btn go">${svg(stop, 16)}Stop</span>`)}
    <div style="flex:1;overflow:hidden;padding:20px 20px 0;display:flex;flex-direction:column;justify-content:flex-end">
      ${line("22:58", "Them", "So the installer is signed now, and the download is about sixty megabytes.")}
      ${line("23:09", "You", "Good. Does it still need the right click to open it the first time?")}
      ${line("23:15", "Them", "No, that went away once it was notarized. You just drag it over and open it.")}
      ${line("23:31", "Them", "The thing I would still like is a short video, a minute at most, for the page.")}
      ${line("23:44", "You", "I can record that on Thursday if somebody writes the script.")}
      ${line("23:52", "Them", "I'll write it. You'll have it by Wednesday night.")}
      ${line("24:06", "Them", "And then for the beta group, are we", "now")}
    </div>
    <div class="row sub" style="padding:12px 20px;border-top:1px solid var(--oh-separator)">${bars(9, 1)}<span>Written on this Mac by Qwen3-ASR. Nothing is uploaded.</span></div>
  </div>`,
};

/** After: notes that point back to the moment they came from. */
const todo = (who, what, t) => `<div class="todo"><span class="box"></span><span style="flex:1"><b style="font-weight:600">${who}</b> ${what} <span class="chip">${t}</span></span></div>`;
const after = {
  left: `<div class="mk" style="height:100%;display:flex;flex-direction:column;padding:28px 24px 20px">
    <h1>Launch planning</h1>
    <p class="sub" style="margin-top:8px">Wednesday, 2:02 to 2:49 PM. You, Dana and one other person.</p>
    <div style="flex:1;overflow:hidden">
      <h2>Decided</h2>
      <p>The beta opens January 20, a week later than planned. <span class="chip">19:26</span></p>
      <p style="margin-top:6px">The page gets a video of a minute or less. <span class="chip">23:31</span></p>
      <h2>To do</h2>
      ${todo("Dana", "writes the video script by Wednesday night", "23:52")}
      ${todo("You", "record the video on Thursday", "23:44")}
      ${todo("No owner yet:", "send the invite to the beta list", "31:18")}
      <h2>Still open</h2>
      <p>Who pays for the signing certificate when it renews. <span class="chip">36:40</span></p>
      <div class="row" style="margin-top:22px;flex-wrap:wrap"><span class="btn go">Add to project wiki</span><span class="btn">${svg(copy, 15)}Copy notes</span></div>
      <div style="margin-top:14px">${pip("idle", 32)}</div>
    </div>
    <div class="composer"><div class="ph">Ask about this meeting</div>
      <div class="row" style="margin-top:14px"><span class="sub">qwen4</span></div></div>
  </div>`,
  right: `<div class="mk" style="height:100%;display:flex;flex-direction:column;position:relative">
    ${paneHead("Transcript", `<span class="btn">${svg(copy, 15)}Copy</span>${svg(close)}`)}
    <div style="flex:1;overflow:hidden;padding:20px 20px 0">
      ${line("19:08", "Dana", "Notarizing took most of a day last time, so I don't trust the thirteenth.")}
      ${line("19:17", "You", "Then let's give it the extra week.")}
      <div style="background:var(--oh-accent-soft);border-radius:10px;padding:10px 10px 1px;margin:0 -10px 14px">${line("19:26", "Dana", "Okay. January twentieth for the beta, and we tell people this week.")}</div>
      ${line("19:40", "Speaker 2", 'I can ask <span class="unsure" id="unsure">Marin</span> for the list. She kept it up to date.')}
      <div style="height:112px"></div>
      ${line("20:02", "Dana", "Please do. It should be about forty people.")}
      ${line("20:11", "You", "Forty is plenty for a first round.")}
    </div>
    <div class="card" style="position:absolute;left:74px;right:24px;top:368px;padding:12px 14px;box-shadow:var(--oh-shadow-pop)">
      <div class="row"><span class="btn" style="padding:0 9px">${svg(play, 15)}4 s</span><span style="flex:1">Pip wasn't sure of this word.</span></div>
      <div class="row" style="margin-top:9px"><span class="btn go">Marin</span><span class="btn">Maren</span><span class="btn">Type it</span></div></div>
    <div class="row sub" style="padding:12px 20px;border-top:1px solid var(--oh-separator)"><span style="flex:1">The audio is deleted tomorrow at 2:49 PM.</span><b style="font-weight:600;color:var(--oh-accent)">Delete now</b></div>
  </div>`,
};

/** A plain stand-in for a video call. */
const tile = (n, hue) => `<div style="background:hsl(${hue} 22% 26%);border-radius:12px;display:grid;place-items:center;position:relative"><span style="width:86px;height:86px;border-radius:50%;background:hsl(${hue} 30% 42%);display:grid;place-items:center;font-size:30px;color:#fff">${n[0]}</span><span style="position:absolute;left:12px;bottom:9px;color:#fff;font-size:13px">${n}</span></div>`;
const callWindow = `<div style="position:absolute;left:70px;top:74px;width:830px;height:560px;border-radius:12px;background:#17191c;box-shadow:0 30px 70px rgba(0,0,0,.35);padding:42px 14px 58px;display:grid;grid-template-columns:1fr 1fr;grid-template-rows:1fr 1fr;gap:10px">
  <span style="position:absolute;left:14px;top:14px;display:flex;gap:8px">${["#ff5f57", "#febc2e", "#28c840"].map((c) => `<i style="width:12px;height:12px;border-radius:50%;background:${c}"></i>`).join("")}</span>
  ${tile("Dana", 200)}${tile("Marcus", 28)}<div style="grid-column:1/3;display:grid;place-items:center"><div style="width:50%;height:100%;display:grid">${tile("You", 160)}</div></div></div>`;

const desktop = (time, barExtra, body) => (dark) => `<div class="mk" style="position:fixed;inset:0;overflow:hidden;background:${dark ? "linear-gradient(#0b1716,#14302b)" : "linear-gradient(#cfe3e1,#eef5f3)"}">
  <div style="height:28px;display:flex;align-items:center;justify-content:flex-end;gap:16px;padding:0 16px;font-size:13px;font-weight:500;background:${dark ? "rgba(10,14,14,.6)" : "rgba(255,255,255,.55)"}">${barExtra(dark)}<span>Wed Dec 23</span><span>${time}</span></div>
  ${callWindow}${body(dark)}</div>`;
const barPip = (dark, extra = "") => `<span style="display:flex;align-items:center;gap:6px;height:22px;padding:0 7px;border-radius:5px;background:${dark ? "rgba(255,255,255,.18)" : "rgba(0,0,0,.09)"}"><img src="${png("brand/pip/menubar/idle.png")}" style="height:18px;image-rendering:pixelated;${dark ? "filter:invert(1)" : ""}">${extra}</span>`;

const mrow = (title, o = {}) => `<div style="display:flex;align-items:center;gap:10px;padding:${o.sub ? "5px" : "3px"} 10px;border-radius:6px;${o.hot ? "background:var(--oh-accent);color:var(--oh-on-accent)" : ""}"><span style="width:18px;display:grid">${o.icon ? svg(o.icon, 17) : ""}</span><span style="flex:1;line-height:1.3">${title}${o.sub ? `<br><span style="font-size:11.5px;opacity:.75">${o.sub}</span>` : ""}</span><span style="opacity:.5">${o.key ?? ""}</span></div>`;
const msep = '<div style="height:1px;background:var(--oh-separator);margin:5px 10px"></div>';

const offer = desktop(
  "2:01 PM",
  (d) => barPip(d),
  () => `<div style="position:absolute;right:128px;top:34px;width:318px;padding:6px;border-radius:12px;background:var(--oh-elevated);box-shadow:var(--oh-shadow-pop),0 18px 50px rgba(0,0,0,.25);font-size:13.5px">
    <div class="row" style="padding:6px 8px 8px">${pip("listening", 40)}<div style="line-height:1.35"><b style="font-weight:600">Good afternoon</b><br><span class="sub" style="font-size:12px">Zoom is on a call</span></div></div>${msep}
    ${mrow("Listen to This Call…", { icon: wave, sub: "Writes down what's said, on this Mac", hot: true })}
    ${mrow("Not for This Call", {})}${msep}
    ${mrow("Quick Ask", { key: "⌥Space" })}${mrow("New Chat", { key: "⌘N" })}${mrow("Model: qwen4", { key: "›" })}${msep}
    ${mrow("Open Outrein", { key: "⌘O" })}${mrow("Settings…", { key: "⌘," })}</div>`,
);

const field = (l, v) => `<div class="row" style="height:42px;border-top:1px solid var(--oh-separator)"><span class="sub" style="width:92px;font-size:14px">${l}</span><span style="flex:1">${v}</span>${svg(chev, 16)}</div>`;
const start = desktop(
  "2:02 PM",
  (d) => barPip(d),
  (d) => `<div style="position:absolute;inset:28px 0 0;background:${d ? "rgba(0,0,0,.28)" : "rgba(15,40,35,.14)"}"></div>
  <div style="position:absolute;left:50%;top:112px;transform:translateX(-50%);width:480px;padding:24px 26px;border-radius:18px;background:var(--oh-elevated);box-shadow:var(--oh-shadow-pop),0 30px 80px rgba(0,0,0,.3)">
    <div class="row" style="gap:14px">${pip("listening", 56)}<div><h1 style="font-size:26px">Listen to this call?</h1><p class="sub" style="margin-top:4px;font-size:14px">Pip writes down both sides. No one new joins the call.</p></div></div>
    <div style="margin-top:18px">${field("Call", "Zoom")}${field("Microphone", "AirPods Pro")}${field("File under", "Outrein launch")}</div>
    <div style="margin-top:4px;padding:14px;border-radius:12px;background:var(--oh-lamp-soft)"><p style="font-weight:600;font-size:14px">Tell people first</p>
      <p style="font-size:14px;margin-top:2px">Zoom won't show that you're doing this, and many places require everyone's yes.</p>
      <div class="row" style="margin-top:10px"><span class="btn" style="background:var(--oh-elevated)">${svg(copy, 15)}Copy a line for the chat</span></div></div>
    <div class="row" style="margin-top:20px;justify-content:flex-end"><span class="btn">Cancel</span><span class="btn go">Start listening</span></div></div>`,
);

const during = desktop(
  "2:26 PM",
  (d) => barPip(d, `<span style="font-variant-numeric:tabular-nums">24:10</span>`),
  () => `<div style="position:absolute;right:28px;bottom:36px;width:316px;padding:12px 14px;border-radius:18px;background:var(--oh-elevated);box-shadow:var(--oh-shadow-pop),0 18px 50px rgba(0,0,0,.28)">
    <div class="row">${pip("listening", 40)}<div style="flex:1;line-height:1.35"><div class="live" style="font-size:14px">Listening 24:10</div>
      <div class="row sub" style="gap:6px;font-size:12px">You ${bars(6, 0.4)}<span style="width:4px"></span>Them ${bars(6, 2.2)}</div></div>
      <span class="btn" style="padding:0 8px" title="Pause">${svg(pause, 16)}</span><span class="btn go" style="padding:0 10px">Stop</span></div>
    <div class="composer" style="margin-top:12px;padding:8px 12px;border-radius:12px;background:var(--oh-content);box-shadow:none;font-size:14px"><span class="ph">Jot a note</span></div></div>`,
);

const browser = await chromium.launch();
async function open(theme, hash, w, h) {
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 2, colorScheme: theme, reducedMotion: "reduce" });
  const p = await ctx.newPage();
  await p.goto(`${base}/?preview=1&lab=0#${hash}`);
  await p.waitForSelector("text=Outrein");
  await p.waitForTimeout(1200);
  await p.addStyleTag({ content: CSS });
  return p;
}
const save = async (p, name, theme) => {
  await p.waitForTimeout(150);
  // The toolbar repeats the preview chat's own title once its heading is gone.
  await p.evaluate(() => {
    for (const e of document.querySelectorAll("body *")) if (!e.children.length && e.textContent === "Tip calculator") e.style.visibility = "hidden";
  });
  await p.screenshot({ path: join(here, `${name}-${theme}.png`) });
  await p.context().close();
};
/** Puts the meeting on top of the Recents list, the way any chat would be. */
const sidebar = (p, running) =>
  p.evaluate((running) => {
    const row = [...document.querySelectorAll('[role="button"]')].find((e) => e.textContent.trim() === "What is 17 × 23?");
    const mine = row.cloneNode(true);
    mine.querySelector("p").textContent = "Launch planning";
    mine.style.background = "var(--oh-accent-soft)";
    if (running) mine.insertAdjacentHTML("beforeend", '<span style="width:8px;height:8px;border-radius:50%;background:var(--oh-lamp-mark)"></span>');
    row.before(mine);
    const project = document.querySelector('button[aria-label^="Project:"] span span, button[aria-label^="Project:"] span:not(:empty)');
    if (project) project.textContent = "Outrein launch";
    const tab = [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === "New chat" && b.getBoundingClientRect().x > 272);
    const walk = document.createTreeWalker(tab, NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) if (walk.currentNode.data.trim() === "New chat") walk.currentNode.data = "Launch planning";
  }, running);

await Promise.all(
  ["light", "dark"].map(async (theme) => {
    for (const [name, scene, running] of [["live", live, true], ["after", after, false]]) {
      const p = await open(theme, "artifact", 1280, 820);
      await sidebar(p, running);
      await p.evaluate(({ left, right }) => {
        const aside = document.querySelector('aside[aria-label$="panel"]');
        const chat = aside.previousElementSibling;
        aside.innerHTML = right;
        chat.innerHTML = left;
      }, scene);
      await save(p, name, theme);
    }
    const home = await open(theme, "home", 1180, 780);
    await home.evaluate((icon) => {
      const b = [...document.querySelectorAll("button")].find((e) => e.textContent.trim() === "Review changes");
      const mine = b.cloneNode(true);
      mine.querySelector("svg").outerHTML = icon;
      const walk = document.createTreeWalker(mine, NodeFilter.SHOW_TEXT);
      while (walk.nextNode()) if (walk.currentNode.data.trim() === "Review changes") walk.currentNode.data = "Listen to a call";
      b.after(mine);
    }, svg(wave, 20));
    await save(home, "home", theme);
    for (const [name, scene] of Object.entries({ offer, start, during })) {
      const p = await open(theme, "home", 1180, 720);
      await p.evaluate((html) => { Object.assign(document.querySelector("#root").style, { position: "fixed", left: "-9999px" }); document.body.insertAdjacentHTML("beforeend", html); }, scene(theme === "dark"));
      await save(p, name, theme);
    }
  }),
);
await browser.close();
