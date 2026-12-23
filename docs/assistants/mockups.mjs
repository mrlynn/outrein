// Design mockups for docs/plan-assistants.md. None of this is built yet.
// The window, sidebar, colours and birds are the app's own preview; the
// assistant parts are drawn over it. Run `npm run dev` first, then:
//   node docs/assistants/mockups.mjs [name…]
// It writes PNGs; the plan uses WebP copies of them.
import { createRequire } from "node:module";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
const { chromium } = createRequire(import.meta.url)("playwright");

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const base = process.env.OUTREIN_PREVIEW ?? "http://localhost:1420";
const only = process.argv.slice(2);
const png = (p) => "data:image/png;base64," + readFileSync(join(root, p)).toString("base64");

// Each bird is a pose already in src/art/pip/scenes.png, printed in its own ink.
const POSE = { pip: null, wren: "journal", rook: "lab", scout: "search", fern: "memory", box: "empty" };
const SCENES = ["journal", "memory", "project", "lab", "subagents", "search", "empty", "settings"];
const bird = (who, size) => {
  if (!POSE[who]) return `<span class="pip engraved-idle" style="width:${size}px;height:${size}px;display:inline-block;flex:none"></span>`;
  const i = SCENES.indexOf(POSE[who]);
  return `<span class="b-${who}" style="display:inline-block;flex:none;line-height:0"><span class="pip" style="width:${size}px;height:${size}px;display:inline-block;background-image:url(/src/art/pip/scenes.png);background-size:400% 400%;background-position:${((i % 2) * 200) / 3}% ${(Math.floor(i / 2) * 100) / 3}%;image-rendering:auto;filter:url(#pip-ink)"></span></span>`;
};
const svg = (d, s = 18) => `<svg width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" style="flex:none">${d}</svg>`;
const chev = '<path d="m7 10 5 5 5-5"/>';
const plus = '<path d="M12 5v14M5 12h14"/>';
const check = '<path d="m5 12.5 4.5 4.5L19 7.5"/>';
const pin = '<path d="M9 4h6l-1 6 3 3H7l3-3zM12 13v7"/>';
const up = '<path d="M12 19V6M6 11.5 12 5.5l6 6"/>';
const wave = '<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10.5v3"/>';
const chat = '<path d="M4 5h16v11H8l-4 4z"/>';

const CSS = `
.b-wren{filter:hue-rotate(62deg) saturate(.8)}.b-rook{filter:hue-rotate(118deg) saturate(.75)}
.b-scout{filter:hue-rotate(218deg) saturate(.75)}.b-fern{filter:hue-rotate(-52deg) saturate(.8)}
.mk{font-family:Inter,var(--oh-font-ui);color:var(--oh-label);font-size:15px;line-height:1.5}
.mk *{box-sizing:border-box}.mk p,.mk h1{margin:0}
.mk h1{font-family:var(--oh-font-display);font-weight:500;font-size:28px;line-height:1.15}
.mk .sub{color:var(--oh-label-2);font-size:13px}
.mk .lab{font-size:13px;font-weight:600;color:var(--oh-label-2)}
.mk .row{display:flex;align-items:center;gap:10px}
.mk .btn{display:inline-flex;align-items:center;gap:6px;height:30px;padding:0 12px;border-radius:10px;font-size:14px;font-weight:500;background:var(--oh-fill-2);white-space:nowrap}
.mk .btn.go,.mk .send{background:var(--oh-accent);color:var(--oh-on-accent)}
.mk .send{width:34px;height:34px;border-radius:50%;display:grid;place-items:center;flex:none}
.mk .in{background:var(--oh-content);border:1px solid var(--oh-separator);border-radius:10px;padding:8px 12px;font-size:15px}
.mk .ph{color:var(--oh-label-3)}
.mk .pop,.mk.pop{z-index:5;background:var(--oh-elevated);border-radius:14px;box-shadow:var(--oh-shadow-pop),0 14px 44px rgba(0,0,0,.2)}
.mk kbd{font:600 12px Inter;color:var(--oh-label-2);margin-right:4px}
.mk .sw{width:34px;height:20px;border-radius:10px;background:var(--oh-fill-2);position:relative;flex:none}
.mk .sw::after{content:"";position:absolute;width:16px;height:16px;top:2px;left:2px;border-radius:50%;background:#fff;box-shadow:0 1px 2px rgba(0,0,0,.3)}
.mk .sw.on{background:var(--oh-accent)}.mk .sw.on::after{left:16px}
.mk .bubble{align-self:flex-end;background:var(--oh-elevated);border-radius:16px;box-shadow:var(--oh-shadow-card);padding:8px 14px;max-width:85%}
.perch{position:absolute;left:18px;bottom:calc(100% - 9px);display:flex;align-items:flex-end;gap:10px;z-index:2}
.perch>span{display:flex;flex-direction:column;align-items:center;font:500 12.5px/1 Inter;color:var(--oh-label-2);gap:2px}
`;

const CAST = {
  pip: ["Pip", "Helps with anything"],
  wren: ["Wren", "Edits your writing and keeps your voice"],
  rook: ["Rook", "Reads code and looks for what breaks"],
  scout: ["Scout", "Looks things up and shows the source"],
};
const who = (k, o = {}) => `<div class="row" style="padding:6px 10px;border-radius:9px;${o.hot ? "background:var(--oh-accent-soft)" : ""}">${bird(k, 38)}<div style="flex:1;min-width:0;line-height:1.3"><div style="font-weight:600">${CAST[k][0]}</div><div class="sub">${CAST[k][1]}</div></div>${o.on ? svg(check, 17) : `<span class="ph" style="font-size:13px">${o.key ?? ""}</span>`}</div>`;
const sep = '<div style="height:1px;background:var(--oh-separator);margin:5px 10px"></div>';
const plain = (t, o = {}) => `<div class="row" style="padding:6px 12px;border-radius:8px;font-size:14px;${o.hot ? "background:var(--oh-accent);color:var(--oh-on-accent)" : ""}">${o.icon ? svg(o.icon, 17) : ""}<span style="flex:1">${t}</span><span style="opacity:.55">${o.key ?? ""}</span></div>`;

const lights = `<span style="display:flex;gap:8px">${["#ff5f57", "#febc2e", "#28c840"].map((c) => `<i style="width:12px;height:12px;border-radius:50%;background:${c}"></i>`).join("")}</span>`;
const desktop = (dark, body, bar = "") => `<div class="mk" style="position:fixed;inset:0;overflow:hidden;background:${dark ? "linear-gradient(#0b1716,#14302b)" : "linear-gradient(#cfe3e1,#eef5f3)"}">
  <div style="height:28px;display:flex;align-items:center;justify-content:flex-end;gap:16px;padding:0 16px;font-size:13px;font-weight:500;background:${dark ? "rgba(10,14,14,.6)" : "rgba(255,255,255,.55)"}"><span style="display:flex;align-items:center;height:22px;padding:0 7px;border-radius:5px;${bar}"><img src="${png("brand/pip/menubar/idle.png")}" style="height:18px;image-rendering:pixelated;${dark ? "filter:invert(1)" : ""}"></span><span>Wed Dec 23</span><span>2:01 PM</span></div>${body}</div>`;
/** Someone else's app, so the panel has something to float over. */
const letter = `<div style="position:absolute;left:90px;top:70px;width:1000px;height:610px;border-radius:12px;background:var(--oh-elevated);box-shadow:0 30px 70px rgba(0,0,0,.28);padding:16px;opacity:.93">${lights}<div style="padding:34px 90px;font:17px/1.75 Georgia,serif;color:var(--oh-label-2)"><p style="font-size:26px;color:var(--oh-label)">Garden notes for the spring</p><p style="margin-top:14px">The beds on the south side get about six hours of sun by the middle of March. Last year the tomatoes went in too early and we lost half of them to a cold week.</p><p style="margin-top:14px">This year I want to start them inside and move them out once the nights stay warm.</p></div></div>`;

const panel = `<div class="pop" style="position:absolute;left:250px;top:150px;width:680px">
  <div class="row" style="padding:14px 16px;gap:12px">${bird("scout", 48)}<span class="ph" style="flex:1;font-size:21px">Ask Scout a follow-up</span><span class="btn">qwen3:4b${svg(chev, 15)}</span><span class="btn" style="padding:0 7px;color:var(--oh-accent);background:var(--oh-accent-soft)">${svg(pin, 17)}</span></div>
  <div class="row" style="padding:0 16px 10px;gap:4px">${["pip", "wren", "rook", "scout"].map((k) => `<span class="row" style="gap:4px;padding:2px 10px 2px 4px;border-radius:9px;font-size:13.5px;font-weight:500;${k === "scout" ? "background:var(--oh-accent-soft)" : "color:var(--oh-label-2)"}">${bird(k, 28)}${CAST[k][0]}</span>`).join("")}<span style="flex:1"></span><span class="sub"><kbd>Tab</kbd>Next</span></div>
  <div style="border-top:1px solid var(--oh-separator);padding:14px 20px 16px"><p style="font-weight:600;color:var(--oh-label-2)">When is it safe to move tomatoes outside?</p>
  <p style="margin-top:8px;font-size:17px">Wait until nights stay above 50°F, which is usually a couple of weeks after your last frost. Give the plants a week of longer and longer days outside first.</p>
  <p style="margin-top:8px;font-size:17px">I don't know your last frost date. Tell me where you are and I'll look it up in a full chat.</p></div>
  <div class="row sub" style="border-top:1px solid var(--oh-separator);padding:8px 20px;gap:18px"><span><kbd>↩</kbd>Ask</span><span><kbd>⌘↩</kbd>Continue in a chat with Scout</span><span><kbd>⌘N</kbd>New question</span><span style="flex:1"></span><span><kbd>Esc</kbd>Close</span></div></div>`;

const menu = `<div class="pop" style="position:absolute;right:128px;top:34px;width:300px;padding:6px;font-size:13.5px">
  <div class="row" style="padding:6px 8px 8px">${bird("pip", 40)}<div style="line-height:1.35"><b style="font-weight:600">Good afternoon</b><br><span class="sub" style="font-size:12px">Zoom is on a call</span></div></div>${sep}
  ${plain("Listen to This Call…", { icon: wave })}${sep}
  ${plain("Quick Ask", { key: "⌥Space" })}${plain("Ask an Assistant", { key: "›", hot: true })}${plain("New Chat", { key: "⌘N" })}${plain("Model: qwen4", { key: "›" })}${sep}
  ${plain("Open Outrein", { key: "⌘O" })}${plain("Settings…", { key: "⌘," })}</div>
  <div class="pop" style="position:absolute;right:434px;top:168px;width:210px;padding:6px">${["Pip", "Wren", "Rook", "Scout"].map((n) => plain(n)).join("")}${sep}${plain("New Assistant…")}</div>`;

const can = (t, s, on) => `<div class="row" style="padding:7px 0;border-top:1px solid var(--oh-separator)"><div style="flex:1;line-height:1.35">${t}<div class="sub">${s}</div></div><span class="sw ${on ? "on" : ""}"></span></div>`;
const make = `<div style="position:fixed;inset:0;z-index:4;background:rgba(10,30,26,.3)"></div>
  <div class="mk pop" style="position:fixed;left:90px;top:34px;width:1000px;height:712px;border-radius:18px;display:grid;grid-template-columns:1fr 400px;overflow:hidden">
  <div style="padding:26px 30px;display:flex;flex-direction:column;gap:14px">
    <div class="row" style="gap:16px">${bird("wren", 84)}<div style="flex:1"><div class="lab">Name</div><div class="in" style="font:500 22px var(--oh-font-display);padding:5px 12px">Wren</div></div></div>
    <div class="row" style="gap:4px">${["wren", "rook", "scout", "fern", "box"].map((k, i) => `<span style="padding:3px;border-radius:10px;${i ? "" : "background:var(--oh-accent-soft);outline:1.5px solid var(--oh-accent)"}">${bird(k, 42)}</span>`).join("")}<span class="sub" style="margin-left:8px">or use an emoji</span></div>
    <div><div class="lab">What should Wren help with?</div><div class="in" style="margin-top:4px">Edit what I write. Cut what isn't needed and keep it sounding like me.</div></div>
    <div><div class="lab">How should Wren sound?</div><div class="row" style="margin-top:5px;gap:6px">${["Warm", "Plain", "Brief", "Playful", "Blunt"].map((t) => `<span class="btn" style="${/Plain|Brief/.test(t) ? "background:var(--oh-accent-soft);box-shadow:inset 0 0 0 1.5px var(--oh-accent)" : ""}">${t}</span>`).join("")}</div>
      <div class="in" style="margin-top:8px"><span class="sub">Something Wren would say</span><br>The second paragraph says it better. I'd start there.</div></div>
    <div><div class="lab" style="margin-bottom:4px">What may Wren do?</div>${can("Read files", "In the chat's folder", true)}${can("Change files", "Shows you the edit first", false)}${can("Go online", "Web search and pages", false)}${can("Run commands", "", false)}</div>
    <div class="row sub" style="margin-top:auto">Model: whichever you're using${svg(chev, 15)}<span style="flex:1"></span>More settings</div>
  </div>
  <div style="background:var(--oh-content);border-left:1px solid var(--oh-separator);padding:26px 22px;display:flex;flex-direction:column">
    <h1 style="font-size:22px">Try Wren</h1><p class="sub">Nothing here is saved.</p>
    <div style="flex:1;display:flex;flex-direction:column;justify-content:flex-end;gap:12px;padding-bottom:14px"><div class="bubble">I am writing to let you know that we will unfortunately not be able to attend on Saturday.</div>
      <div><p style="font-size:16px">Try: “We can't make it Saturday. I'm sorry to miss it.”</p><p style="font-size:16px;margin-top:8px">You don't need “I am writing to let you know.” They're reading it.</p></div>${bird("wren", 40)}</div>
    <div class="in row"><span class="ph" style="flex:1">Say something to Wren</span><span class="send">${svg(up)}</span></div>
    <div class="row" style="margin-top:16px;justify-content:flex-end"><span class="btn">Cancel</span><span class="btn go">Save Wren</span></div></div></div>`;

const miniWindow = (x, y, w, h, body) => `<div style="position:absolute;left:${x}px;top:${y}px;width:${w}px;height:${h}px;border-radius:12px;overflow:hidden;background:var(--oh-content);box-shadow:0 26px 64px rgba(0,0,0,.3);display:grid">${body}</div>`;
const side = (rows) => `<div style="background:var(--oh-sidebar,var(--oh-fill));padding:14px 12px;border-right:1px solid var(--oh-separator)">${lights}<div style="margin-top:18px">${rows}</div></div>`;
const wins = miniWindow(40, 60, 760, 560, `<div style="display:grid;grid-template-columns:200px 1fr">${side(["New chat", "Search", "Model hub", "Recipes", "Dream Journal"].map((t) => plain(t, { icon: chat })).join("") + '<div class="lab" style="padding:12px 12px 4px">Recents</div>' + ["Plan the garden beds", "Summarize the Q3 report", "Fix the flaky upload"].map((t) => plain(t, { icon: chat })).join(""))}<div style="padding:180px 50px;"><h1 style="font-size:34px">Where should we pick up?</h1><div class="in" style="height:90px;margin-top:18px;border-radius:16px"><span class="ph">Ask anything</span></div></div></div>`)
  + miniWindow(400, 190, 740, 520, `<div style="display:grid;grid-template-columns:210px 1fr">${side('<div class="lab" style="padding:0 10px 6px">Assistants</div>' + ["wren", "rook", "scout"].map((k, i) => `<div class="row" style="padding:4px 8px;border-radius:9px;${i ? "" : "background:var(--oh-accent-soft)"}">${bird(k, 32)}${CAST[k][0]}</div>`).join("") + '<div class="lab" style="padding:14px 10px 4px">Chats with Wren</div>' + ["Letter to the board", "Wedding toast"].map((t) => plain(t, { icon: chat })).join(""))}<div style="padding:22px 26px;display:flex;flex-direction:column"><h1>Letter to the board</h1><div style="flex:1;display:flex;flex-direction:column;gap:12px;padding-top:20px"><div class="bubble">Can you make this shorter?</div><p style="font-size:16px">Yes. The first two paragraphs say the same thing, so I'd keep the second.</p>${bird("wren", 40)}</div><div class="in row" style="border-radius:16px"><span class="ph" style="flex:1">Message Wren</span><span class="send">${svg(up)}</span></div></div></div>`);

const browser = await chromium.launch();
async function open(theme, hash, w, h, q = "") {
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 2, colorScheme: theme, reducedMotion: "reduce" });
  const p = await ctx.newPage();
  await p.goto(`${base}/?preview=1&lab=0${q}#${hash}`);
  await p.waitForSelector("text=Outrein");
  await p.waitForTimeout(1500);
  await p.addStyleTag({ content: CSS });
  return p;
}
const over = (p, html) => p.evaluate((h) => document.body.insertAdjacentHTML("beforeend", h), html);
const alone = (p, html) => p.evaluate((h) => { Object.assign(document.querySelector("#root").style, { position: "fixed", left: "-9999px" }); document.body.insertAdjacentHTML("beforeend", h); }, html);
/** Birds on the composer's edge, and a name where Tools › Assistant was. */
const perch = (p, small, big, name, copy) => p.evaluate(({ small, big, name, copy }) => {
  const spot = document.querySelector(".home-perch");
  spot.innerHTML = big;
  spot.insertAdjacentHTML("beforebegin", `<div class="perch">${small}</div>`);
  const h1 = document.querySelector("main h1");
  h1.style.marginBottom = "74px";
  if (copy) h1.textContent = copy.greeting;
  const ta = document.querySelector("main textarea");
  if (copy) ta.placeholder = copy.ph;
  const model = document.querySelector('main button[aria-label^="Model:"]');
  const mine = model.cloneNode(true);
  mine.querySelector("span").textContent = name;
  mine.style.fontWeight = 600;
  model.before(mine);
  if (copy) document.querySelector('nav[aria-label="Quick actions"]').innerHTML = `<span class="mk" style="padding:6px 10px;font-size:14px;color:var(--oh-label-2)">${copy.can}</span>`;
}, { small, big, name, copy });
const small = (ks) => ks.map((k) => `<span>${CAST[k][0]}${bird(k, 46)}</span>`).join("") + `<span style="align-self:flex-end;padding-bottom:16px;color:var(--oh-label-3)">${svg(plus, 18)}</span>`;

const shots = {
  "option-sidebar": async (t) => {
    const p = await open(t, "home", 1180, 780, "&crowd=1");
    await p.evaluate((rows) => { document.querySelector('nav[aria-label="Projects"]').insertAdjacentHTML("beforebegin", rows); },
      `<div class="mk"><div class="lab row" style="padding:10px 18px 4px;font-size:12.5px"><span style="flex:1">Assistants</span>${svg(plus, 15)}</div>${["wren", "rook", "scout"].map((k) => `<div class="row" style="height:30px;padding:0 16px;gap:8px">${bird(k, 26)}${CAST[k][0]}</div>`).join("")}</div>`);
    return p;
  },
  "option-window": async (t) => { const p = await open(t, "home", 1180, 740); await alone(p, desktop(t === "dark", wins)); return p; },
  home: async (t) => { const p = await open(t, "home", 1180, 780, "&crowd=1"); await perch(p, small(["wren", "rook", "scout"]), bird("pip", 80), "Pip"); return p; },
  "home-wren": async (t) => {
    const p = await open(t, "home", 1180, 780, "&crowd=1");
    await perch(p, small(["pip", "rook", "scout"]), bird("wren", 80), "Wren", { greeting: "What are we writing?", ph: "Paste a draft, or tell Wren what it's for", can: "Wren can read files. Changing files, going online and running commands are off." });
    return p;
  },
  chat: async (t) => {
    const p = await open(t, "modes", 1180, 780);
    await p.evaluate(({ body, birds, pop }) => {
      const h1 = [...document.querySelectorAll("h1")].at(-1);
      h1.textContent = "Letter to the board";
      const tail = [...document.querySelectorAll("p,div,span")].filter((e) => e.children.length === 0 && /upload test fails/.test(e.textContent)).at(-1);
      // Replace the whole message column, which starts right under the title.
      let col = tail; while (!col.contains(h1)) { if (col.parentElement.contains(h1)) break; col = col.parentElement; }
      while (col.nextElementSibling) col.nextElementSibling.remove();
      col.innerHTML = body;
      for (const [name, b] of Object.entries(birds)) {
        const row = [...document.querySelectorAll('[role="button"]')].find((e) => e.textContent.trim() === name);
        const icon = row.querySelector("svg");
        icon.outerHTML = b;
      }
      const first = [...document.querySelectorAll('[role="button"]')].find((e) => e.textContent.trim() === "What is 17 × 23?");
      first.querySelector("p").textContent = "Letter to the board";
      first.style.background = "var(--oh-accent-soft)";
      const tools = document.querySelector('button[aria-label="Chat options"]');
      const mine = tools.cloneNode(true);
      mine.childNodes[0].textContent = "Wren";
      Object.assign(mine.style, { fontWeight: 600, background: "var(--oh-accent-soft)" });
      tools.before(mine);
      document.querySelector("textarea").placeholder = "Message Wren";
      const r = mine.getBoundingClientRect();
      document.body.insertAdjacentHTML("beforeend", `<div class="mk pop" style="position:fixed;left:${r.left}px;bottom:${innerHeight - r.top + 8}px;width:350px;padding:6px">${pop}</div>`);
    }, {
      body: `<div class="mk" style="display:flex;flex-direction:column;gap:14px;padding-top:12px"><div class="bubble">Can you make this shorter? I don't want to sound annoyed.</div><div><div class="lab">Wren <span style="font-weight:400;color:var(--oh-label-3)">qwen3:8b</span></div><p style="font-size:17px;margin-top:4px">Your first two paragraphs say the same thing, so I kept the second. The only line that sounded annoyed was “as I have said before.” I took it out.</p></div>${bird("wren", 40)}</div>`,
      birds: { "What is 17 × 23?": bird("wren", 24), "Summarize the Q3 report": bird("scout", 24), "Fix the flaky upload test": bird("rook", 24), "Draft a reply to the landlord": bird("wren", 24) },
      pop: `${who("pip")}${who("wren", { on: true, hot: true })}${who("rook")}${who("scout")}${sep}${plain("New assistant…", { icon: plus })}${plain("Edit Wren…")}`,
    });
    return p;
  },
  panel: async (t) => { const p = await open(t, "home", 1180, 740); await alone(p, desktop(t === "dark", letter + panel)); return p; },
  make: async (t) => { const p = await open(t, "home", 1180, 780); await over(p, make); return p; },
  menu: async (t) => { const p = await open(t, "home", 1180, 470); await alone(p, desktop(t === "dark", menu, t === "dark" ? "background:rgba(255,255,255,.18)" : "background:rgba(0,0,0,.09)")); return p; },
};
for (const theme of ["light", "dark"])
  await Promise.all(Object.entries(shots).filter(([n]) => !only.length || only.includes(n)).map(async ([name, make]) => {
    const p = await make(theme);
    await p.waitForTimeout(400);
    await p.screenshot({ path: join(here, `${name}-${theme}.png`) });
    await p.context().close();
  }));
await browser.close();
