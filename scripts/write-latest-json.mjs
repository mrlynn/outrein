#!/usr/bin/env node
/**
 * Writes the static latest.json the Tauri updater reads.
 *
 *   node scripts/write-latest-json.mjs <version> <notes-file> <sig-file> <repo> <tag> <out-file>
 *
 * Both Mac architectures point at the same universal Outrein.app.tar.gz.
 */
import fs from "node:fs";

const [version, notesPath, sigPath, repo, tag, outPath] = process.argv.slice(2);
if (!version || !notesPath || !sigPath || !repo || !tag || !outPath) {
  console.error(
    "usage: node scripts/write-latest-json.mjs <version> <notes-file> <sig-file> <repo> <tag> <out-file>",
  );
  process.exit(1);
}

const notes = fs.readFileSync(notesPath, "utf8").trim();
const signature = fs.readFileSync(sigPath, "utf8").trim();
if (!signature) {
  console.error("the updater signature file is empty");
  process.exit(1);
}

const url = `https://github.com/${repo}/releases/download/${tag}/Outrein.app.tar.gz`;
const pubDate = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
const platform = { signature, url };
const manifest = {
  version,
  notes,
  pub_date: pubDate,
  platforms: {
    "darwin-aarch64": platform,
    "darwin-x86_64": platform,
  },
};

fs.writeFileSync(outPath, `${JSON.stringify(manifest, null, 2)}\n`);
