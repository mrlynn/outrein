// Renders the menu bar design mockups: node docs/menu-bar/mockups.mjs
// Needs Playwright (preinstalled in CI images) and the glyphs from
// brand/pip/menubar.py. Writes docs/menu-bar/<scene>-<theme>.png.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const png = (p) => "data:image/png;base64," + readFileSync(join(root, p)).toString("base64");
const glyph = (n) => png(`brand/pip/menubar/${n}.png`);
const pip = (n) => png(`brand/pip/${n}.png`);

const I = {
  shield: '<path d="M8 1.8 3 3.6v4c0 3.1 2.1 5.4 5 6.6 2.9-1.2 5-3.5 5-6.6v-4z"/><path d="m5.8 8 1.6 1.6 3-3.2"/>',
  check: '<circle cx="8" cy="8" r="6"/><path d="m5.4 8.2 1.8 1.8 3.4-3.6"/>',
  warn: '<path d="M8 2.2 14 13H2z"/><path d="M8 6.4v3M8 11.2v.2"/>',
  gear: '<circle cx="8" cy="8" r="2.2"/><path d="M8 1.8v2M8 12.2v2M1.8 8h2M12.2 8h2M3.6 3.6 5 5M11 11l1.4 1.4M3.6 12.4 5 11M11 5l1.4-1.4"/>',
  book: '<path d="M2.5 3.2c2-.8 3.8-.6 5.5.6 1.7-1.2 3.5-1.4 5.5-.6v9.4c-2-.8-3.8-.6-5.5.6-1.7-1.2-3.5-1.4-5.5-.6z"/><path d="M8 3.8v9.4"/>',
  sparkle: '<path d="M7 2.5c.4 2.6 1.4 3.6 4 4-2.6.4-3.6 1.4-4 4-.4-2.6-1.4-3.6-4-4 2.6-.4 3.6-1.4 4-4zM12.3 9.8c.2 1.2.6 1.6 1.8 1.8-1.2.2-1.6.6-1.8 1.8-.2-1.2-.6-1.6-1.8-1.8 1.2-.2 1.6-.6 1.8-1.8z"/>',
  chip: '<rect x="4" y="4" width="8" height="8" rx="1.4"/><path d="M6.2 1.8v2.2M9.8 1.8v2.2M6.2 12v2.2M9.8 12v2.2M1.8 6.2H4M1.8 9.8H4M12 6.2h2.2M12 9.8h2.2"/>',
  moon: '<path d="M12.8 10.2A5.6 5.6 0 0 1 5.8 3.2a5.6 5.6 0 1 0 7 7z"/>',
  bolt: '<path d="M9 1.8 3.6 9h4l-1 5.2L12.4 7h-4z"/>',
  plus: '<path d="M8 3v10M3 8h10"/>',
  window: '<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M2 6h12"/>',
  stop: '<rect x="2.5" y="2.5" width="11" height="11" rx="3"/><rect x="6" y="6" width="4" height="4" rx=".6" fill="currentColor" stroke="none"/>',
  sun: '<circle cx="8" cy="8" r="2.6"/><path d="M8 1.8v1.6M8 12.6v1.6M1.8 8h1.6M12.6 8h1.6M3.6 3.6l1.1 1.1M11.3 11.3l1.1 1.1M3.6 12.4l1.1-1.1M11.3 4.7l1.1-1.1"/>',
  unload: '<path d="M8 2v7M5 6l3 3 3-3M3 13h10"/>',
};
const icon = (k, cls = "") =>
  `<svg class="ic ${cls}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">${I[k]}</svg>`;
const bird = (n) => `<img class="ic birdic" src="${glyph(n)}">`;

// One menu row. kind: item | header | sep | head (custom header view)
const row = (r) => {
  if (r === "-") return '<div class="sep"></div>';
  if (r.section) return `<div class="section">${r.section}</div>`;
  const cls = ["item", r.hot && "hot", r.off && "off", r.sub && "has-sub", r.bold && "bold"].filter(Boolean).join(" ");
  return `<div class="${cls}">
    <span class="lead">${r.check ? "✓" : ""}</span>
    ${r.icon ? (r.icon.startsWith("bird:") ? bird(r.icon.slice(5)) : icon(r.icon, r.tone || "")) : '<span class="ic"></span>'}
    <span class="txt"><span class="title">${r.title}${r.dot ? '<i class="dot"></i>' : ""}</span>${r.subtitle ? `<span class="subtitle">${r.subtitle}</span>` : ""}</span>
    ${r.badge ? `<span class="badge">${r.badge}</span>` : ""}
    ${r.key ? `<span class="key">${r.key}</span>` : ""}
    ${r.sub ? '<span class="chev">›</span>' : ""}
  </div>`;
};
const header = (h) => `<div class="hdr">
  <img class="pip" src="${pip(h.pip)}">
  <div><div class="hello">${h.hello}</div><div class="status"><i class="led ${h.led || ""}"></i>${h.status}</div></div>
</div>`;

const H = { busy: 620, morning: 524, models: 560, computer: 400 };
const scenes = {
  busy: {
    glyph: "needs",
    menu: {
      header: { pip: "listening", hello: "Good afternoon, Michael", status: "qwen4 ready · Ollama · 31.4 GB in memory" },
      rows: [
        "-",
        { section: "Needs You" },
        { icon: "shield", tone: "accent", title: "Run <code>cargo test</code>?", subtitle: "Fix level 3 collision · Breakout · 12 s ago", sub: true, hot: true },
        "-",
        { section: "Working" },
        { icon: "bird:working-1", title: "Fix level 3 collision", subtitle: "Editing src/level.rs · step 7 · 3 min" },
        { icon: "gear", title: "Ratchet · tune prompts", subtitle: "Cycle 2 of 5 · measuring the candidate" },
        "-",
        { section: "Recent" },
        { icon: "check", tone: "good", title: "Write a README for Breakout", subtitle: "Done 18 min ago", dot: true },
        { icon: "check", tone: "good", title: "Summarise the Sleep PRD", subtitle: "Done 1 h ago" },
        { icon: "warn", tone: "bad", title: "Compare qwen4 and gemma-4", subtitle: "Stopped: model ran out of memory · 2 h ago" },
        { title: "Show All Chats…", off: false },
        "-",
        { icon: "bolt", title: "Quick Ask", key: "⌥Space" },
        { icon: "plus", title: "New Chat", key: "⌘N" },
        { icon: "chip", title: "Model: qwen4", sub: true },
        { icon: "moon", title: "Go to Sleep…" },
        "-",
        { icon: "window", title: "Open Outrein", key: "⌘O" },
        { title: "Settings…", key: "⌘," },
        { title: "Quit Outrein", key: "⌘Q" },
      ],
    },
    submenu: {
      at: 2,
      rows: [
        { title: "Allow Once", key: "↩", hot: true },
        { title: "Always Allow in Breakout" },
        { title: "Deny", key: "esc" },
        "-",
        { title: "Show in Chat" },
      ],
    },
  },
  morning: {
    glyph: "done",
    menu: {
      header: { pip: "waking", hello: "Good morning, Michael", status: "Slept 6 h 12 min · filed 16 facts" },
      rows: [
        "-",
        { section: "This Morning" },
        { icon: "book", title: "Dream Journal", badge: "4 to review", hot: true },
        { icon: "sparkle", title: "New Models", badge: "3 new", sub: true },
        { icon: "gear", title: "Ratchet", subtitle: "2 of 5 candidates beat the baseline", badge: "2 kept" },
        "-",
        { section: "Recent" },
        { icon: "check", tone: "good", title: "Ratchet · tune prompts", subtitle: "Finished at 3:12 AM · 5 cycles" },
        { icon: "check", tone: "good", title: "Write a README for Breakout", subtitle: "Done yesterday" },
        { title: "Show All Chats…" },
        "-",
        { icon: "bolt", title: "Quick Ask", key: "⌥Space" },
        { icon: "plus", title: "New Chat", key: "⌘N" },
        { icon: "chip", title: "Model: qwen4", sub: true },
        { icon: "moon", title: "Go to Sleep…" },
        "-",
        { icon: "window", title: "Open Outrein", key: "⌘O" },
        { title: "Settings…", key: "⌘," },
        { title: "Quit Outrein", key: "⌘Q" },
      ],
    },
  },
  models: {
    glyph: "idle",
    menu: {
      header: { pip: "idle", hello: "Good evening, Michael", status: "qwen4 ready · Ollama · 37.6 GB in memory" },
      rows: [
        "-",
        { section: "Recent" },
        { icon: "check", tone: "good", title: "Write a README for Breakout", subtitle: "Done 18 min ago" },
        { icon: "check", tone: "good", title: "Summarise the Sleep PRD", subtitle: "Done 1 h ago" },
        { title: "Show All Chats…" },
        "-",
        { icon: "bolt", title: "Quick Ask", key: "⌥Space" },
        { icon: "plus", title: "New Chat", key: "⌘N" },
        { icon: "chip", title: "Model: qwen4", sub: true, hot: true },
        { icon: "moon", title: "Go to Sleep…" },
        "-",
        { icon: "window", title: "Open Outrein", key: "⌘O" },
        { title: "Settings…", key: "⌘," },
        { title: "Quit Outrein", key: "⌘Q" },
      ],
    },
    submenu: {
      at: 8,
      rows: [
        { section: "Ollama · running" },
        { check: true, title: "qwen4", subtitle: "Loaded · 31.4 GB" },
        { title: "qwen3.5:9b", subtitle: "Loaded · 6.2 GB" },
        { title: "gemma-4-12b" },
        { title: "llama-4-scout" },
        "-",
        { icon: "unload", title: "Unload All Models", subtitle: "Frees 37.6 GB", hot: true },
        { title: "Manage Models…" },
      ],
    },
  },
  computer: {
    glyph: "computer",
    menu: {
      header: { pip: "working", hello: "Pip is using Safari", status: "Filling in the order form · step 4", led: "busy" },
      rows: [
        "-",
        { icon: "stop", tone: "bad", title: "Stop Using Apps", key: "esc", hot: true },
        "-",
        { section: "Working" },
        { icon: "bird:working-1", title: "Order more coffee filters", subtitle: "Using Safari · 1 min" },
        "-",
        { icon: "bolt", title: "Quick Ask", key: "⌥Space" },
        { icon: "plus", title: "New Chat", key: "⌘N" },
        "-",
        { icon: "window", title: "Open Outrein", key: "⌘O" },
        { title: "Quit Outrein", key: "⌘Q" },
      ],
    },
  },
};

const statusIcons = (dark) => {
  const c = dark ? "#fff" : "#000";
  return `
  <svg width="17" height="13" viewBox="0 0 17 13"><path d="M8.5 11.6 1 4.2a10.6 10.6 0 0 1 15 0z" fill="${c}" opacity=".9"/></svg>
  <svg width="25" height="12" viewBox="0 0 25 12"><rect x=".5" y=".5" width="21" height="11" rx="3" fill="none" stroke="${c}" opacity=".5"/><rect x="2" y="2" width="15" height="8" rx="1.6" fill="${c}"/><rect x="22.6" y="4" width="1.6" height="4" rx=".8" fill="${c}" opacity=".5"/></svg>
  <svg width="16" height="16" viewBox="0 0 16 16"><circle cx="6" cy="6" r="3" fill="none" stroke="${c}" stroke-width="1.4"/><circle cx="10" cy="10" r="3" fill="${c}"/></svg>
  <span class="clock">Wed Dec 16&nbsp;&nbsp;4:31 PM</span>`;
};

function page(scene, theme) {
  const s = scenes[scene];
  const dark = theme === "dark";
  const sub = s.submenu
    ? `<div class="menu submenu" style="top:${(s.submenu.top ?? 0)}px">${s.submenu.rows.map(row).join("")}</div>`
    : "";
  return `<!doctype html><html><head><meta charset="utf-8"><style>
  :root{
    --label:${dark ? "rgba(255,255,255,.88)" : "rgba(0,0,0,.86)"};
    --second:${dark ? "rgba(255,255,255,.55)" : "rgba(0,0,0,.5)"};
    --third:${dark ? "rgba(255,255,255,.3)" : "rgba(0,0,0,.28)"};
    --menu:${dark ? "rgba(44,44,46,.78)" : "rgba(244,244,246,.8)"};
    --edge:${dark ? "rgba(255,255,255,.14)" : "rgba(0,0,0,.14)"};
    --sel:#0a62d6; --good:${dark ? "#32d74b" : "#1f9d48"}; --bad:${dark ? "#ff9f0a" : "#c96a00"}; --accent:#15975c;
  }
  *{box-sizing:border-box;margin:0}
  body{width:820px;height:${H[scene]}px;overflow:hidden;font:13px/1.2 Inter,-apple-system,sans-serif;font-feature-settings:"cv11","ss01";letter-spacing:-.08px;color:var(--label);
    background:${dark
      ? "radial-gradient(120% 90% at 20% 110%,#123b33 0%,#0d1f26 45%,#0a0f18 100%)"
      : "radial-gradient(120% 90% at 20% 110%,#bfe6d2 0%,#d9eef1 45%,#eef3f8 100%)"};}
  .bar{height:28px;display:flex;align-items:center;justify-content:flex-end;gap:16px;padding:0 14px;
    background:${dark ? "rgba(20,20,22,.55)" : "rgba(255,255,255,.45)"};backdrop-filter:blur(30px);font-weight:500;color:${dark ? "#fff" : "#000"}}
  .bar .left{margin-right:auto;display:flex;gap:18px;font-weight:500}
  .bar .left b{font-weight:700}
  .item-pip{position:relative;height:22px;padding:0 6px;border-radius:5px;display:flex;align-items:center;
    background:${dark ? "rgba(255,255,255,.2)" : "rgba(0,0,0,.1)"}}
  .item-pip img{height:18px;image-rendering:pixelated;${dark ? "filter:invert(1);" : ""}}
  .clock{font-variant-numeric:tabular-nums}
  .menu{position:absolute;min-width:300px;white-space:nowrap;padding:5px;border-radius:11px;background:var(--menu);
    backdrop-filter:blur(40px) saturate(1.6);box-shadow:0 0 0 .5px var(--edge),0 12px 40px rgba(0,0,0,${dark ? ".55" : ".22"}),inset 0 .5px 0 rgba(255,255,255,${dark ? ".12" : ".6"})}
  .main{left:var(--x);top:32px}
  .hdr{display:flex;gap:10px;align-items:center;padding:7px 9px 9px}
  .hdr .pip{width:32px;height:32px;image-rendering:pixelated}
  .hello{font-weight:600;font-size:13px}
  .status{font-size:11px;color:var(--second);margin-top:2px;display:flex;align-items:center;gap:5px}
  .led{width:6px;height:6px;border-radius:3px;background:var(--good)}
  .led.busy{background:var(--bad)}
  .sep{height:1px;margin:5px 10px;background:var(--edge)}
  .section{font-size:11px;font-weight:600;color:var(--second);padding:4px 10px 3px 32px}
  .item{display:flex;align-items:center;gap:0;min-height:22px;padding:3px 9px 3px 0;border-radius:5px;position:relative}
  .item .lead{width:20px;text-align:center;font-size:12px}
  .item .ic{width:16px;height:16px;flex:none;margin-right:7px;color:var(--second)}
  .item .ic.accent{color:var(--accent)} .item .ic.good{color:var(--good)} .item .ic.bad{color:var(--bad)}
  .birdic{image-rendering:pixelated;height:16px!important;width:auto!important;opacity:.75;${dark ? "filter:invert(1);" : ""}}
  .txt{display:flex;flex-direction:column;flex:1;min-width:0}
  .subtitle{font-size:11px;color:var(--second);margin-top:1px}
  .title code{font:12px "JetBrains Mono",monospace}
  .badge{font-size:11px;color:var(--second);margin-left:14px}
  .key{color:var(--third);margin-left:20px;font-size:13px}
  .chev{margin-left:12px;font-size:17px;line-height:10px;color:var(--second)}
  .dot{display:inline-block;width:6px;height:6px;border-radius:3px;background:var(--sel);margin-left:6px;vertical-align:1px}
  .hot{background:var(--sel);color:#fff}
  .hot .ic,.hot .subtitle,.hot .key,.hot .chev,.hot .badge{color:rgba(255,255,255,.85)!important}
  .hot .birdic{filter:invert(1)}
  .off{color:var(--third)}
  .submenu{min-width:250px}
  </style></head><body>
  <div class="bar">
    <div class="left"><b></b><span style="font-weight:700"></span>${"<span>Finder</span><span>File</span><span>Edit</span><span>View</span><span>Go</span><span>Window</span><span>Help</span>".replace("<span>Finder", "<span style='font-weight:700'>Finder")}</div>
    <span class="item-pip" id="pip"><img src="${glyph(s.glyph)}"></span>
    ${statusIcons(dark)}
  </div>
  <div class="menu main" id="menu">${header(s.menu.header)}${s.menu.rows.map(row).join("")}</div>
  ${sub}
  <script>(()=>{
    const pip=document.getElementById('pip').getBoundingClientRect();
    const m=document.getElementById('menu'); m.style.left=Math.min(pip.left-5, innerWidth-m.offsetWidth-8)+'px';
    const sm=document.querySelector('.submenu');
    if(sm){const rows=m.querySelectorAll('.item');const r=rows[${s.submenu?.at ?? 0}].getBoundingClientRect();
      const mr=m.getBoundingClientRect(); sm.style.left=(mr.right-4)+'px'; sm.style.top=(r.top-6)+'px';
      if(sm.getBoundingClientRect().right>innerWidth){sm.style.left=(mr.left-sm.offsetWidth+4)+'px'}}
  })()</script></body></html>`;
}

const browser = await chromium.launch();
const ctx = await browser.newContext({ deviceScaleFactor: 2, viewport: { width: 820, height: 760 } });
const p = await ctx.newPage();
for (const scene of Object.keys(scenes)) {
  for (const theme of ["light", "dark"]) {
    await p.setViewportSize({ width: 820, height: H[scene] });
    await p.setContent(page(scene, theme));
    await p.waitForTimeout(80);
    await p.screenshot({ path: join(here, `${scene}-${theme}.png`) });
  }
}
const STATES = [
  ["idle", "Idle", "Blinks now and then"],
  ["working-1", "Working", "Pecks while a run or Ratchet cycle works"],
  ["needs", "Needs you", "An approval or question is waiting"],
  ["done", "Done", "Hops once, keeps a dot until you look"],
  ["error", "Went wrong", "A run failed; holds until you look"],
  ["sleep-0", "Asleep", "Sleep or Dream is running"],
  ["offline", "Offline", "No model server reachable"],
  ["computer", "Using apps", "Pip is driving another app"],
];
const strip = (theme) => {
  const dark = theme === "dark";
  const fg = dark ? "#fff" : "#000";
  return `<!doctype html><html><head><meta charset="utf-8"><style>
  *{margin:0;box-sizing:border-box} body{width:820px;font:12px Inter,sans-serif;background:${dark ? "#16181c" : "#f3f4f6"};color:${dark ? "rgba(255,255,255,.85)" : "rgba(0,0,0,.82)"};padding:18px 20px}
  h1{font-size:13px;font-weight:600;margin-bottom:12px}
  .grid{display:grid;grid-template-columns:repeat(4,1fr);gap:14px}
  .cell{border-radius:10px;overflow:hidden;background:${dark ? "#202328" : "#fff"};box-shadow:0 0 0 .5px ${dark ? "rgba(255,255,255,.12)" : "rgba(0,0,0,.12)"}}
  .bar{height:28px;display:flex;align-items:center;gap:10px;padding:0 10px;background:${dark ? "#2a2c31" : "#e4e6ea"}}
  .bar img{height:18px;image-rendering:pixelated;${dark ? "filter:invert(1);" : ""}}
  .bar .x1{height:18px;image-rendering:pixelated}
  .bar .sel{background:${dark ? "rgba(255,255,255,.2)" : "rgba(0,0,0,.1)"};border-radius:5px;padding:2px 5px;display:flex}
  .t{padding:8px 10px 10px} .t b{display:block;font-weight:600;margin-bottom:2px} .t span{opacity:.6;font-size:11px}
  .big{display:flex;justify-content:center;padding:10px 0 2px;background:${dark ? "#202328" : "#fff"}}
  .big img{height:72px;image-rendering:pixelated;${dark ? "filter:invert(1);" : ""}}
  </style></head><body><h1>Pip in the menu bar · ${dark ? "dark" : "light"} · 18 pt template glyphs (shown 4× above, real size below)</h1><div class="grid">
  ${STATES.map(([n, t, d]) => `<div class="cell"><div class="big"><img src="${glyph(n)}"></div>
    <div class="bar"><img src="${glyph(n)}"><span class="sel"><img src="${glyph(n)}"></span></div>
    <div class="t"><b>${t}</b><span>${d}</span></div></div>`).join("")}
  </div></body></html>`;
};
for (const theme of ["light", "dark"]) {
  await p.setViewportSize({ width: 820, height: 400 });
  await p.setContent(strip(theme));
  const h = await p.evaluate(() => document.body.scrollHeight);
  await p.setViewportSize({ width: 820, height: h });
  await p.screenshot({ path: join(here, `states-${theme}.png`) });
}
await browser.close();
console.log("done");
