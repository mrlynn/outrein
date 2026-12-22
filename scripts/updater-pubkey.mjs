#!/usr/bin/env node
/** Prints the updater public key from tauri.conf.json, or exits 1 if it is still the placeholder. */
import fs from "node:fs";

const conf = JSON.parse(fs.readFileSync("src-tauri/tauri.conf.json", "utf8"));
const pubkey = String(conf?.plugins?.updater?.pubkey ?? "").trim();
const placeholder = "REPLACE_WITH_TAURI_UPDATER_PUBLIC_KEY";
if (!pubkey || pubkey === placeholder || pubkey.startsWith("REPLACE_")) {
  console.error("tauri.conf.json still has the updater public-key placeholder");
  process.exit(1);
}
process.stdout.write(pubkey);
