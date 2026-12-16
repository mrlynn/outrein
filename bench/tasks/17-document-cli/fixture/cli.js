#!/usr/bin/env node
import { existsSync, readFileSync, writeFileSync } from "node:fs";

const FILE = new URL("./notes.json", import.meta.url);
const load = () => (existsSync(FILE) ? JSON.parse(readFileSync(FILE, "utf8")) : []);
const save = (notes) => writeFileSync(FILE, JSON.stringify(notes, null, 2));
const [cmd, ...args] = process.argv.slice(2);

function fail(msg, code) {
  console.error(msg);
  process.exit(code);
}

switch (cmd) {
  case "add": {
    const tag = args.includes("--tag") ? args[args.indexOf("--tag") + 1] : null;
    const text = args.filter((a, i) => a !== "--tag" && args[i - 1] !== "--tag").join(" ");
    if (!text) fail("add needs some text", 2);
    const notes = load();
    notes.push({ text, tag, at: new Date().toISOString() });
    save(notes);
    break;
  }
  case "search": {
    if (!args[0]) fail("search needs a word", 2);
    const hits = load().filter((n) => n.text.toLowerCase().includes(args[0].toLowerCase()));
    if (hits.length === 0) process.exit(1);
    for (const n of hits) console.log(n.text);
    break;
  }
  case "export": {
    const fmt = args.includes("--format") ? args[args.indexOf("--format") + 1] : "md";
    if (!["md", "csv"].includes(fmt)) fail(`unknown format: ${fmt}`, 2);
    const notes = load();
    console.log(fmt === "csv" ? notes.map((n) => `"${n.text}",${n.tag ?? ""}`).join("\n") : notes.map((n) => `- ${n.text}`).join("\n"));
    break;
  }
  case "clear":
    if (!args.includes("--yes")) fail("clear deletes every note; pass --yes", 2);
    save([]);
    break;
  default:
    fail("usage: cli.js add|search|export|clear", 2);
}
