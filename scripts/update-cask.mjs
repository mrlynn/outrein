#!/usr/bin/env node
/**
 * Write packaging/homebrew/Casks/outrein.rb from a version and the SHA-256 of
 * Outrein.dmg. Used by the release script and by the release workflow.
 *
 *   node scripts/update-cask.mjs 0.6.0 6965…
 *   node scripts/update-cask.mjs 0.6.0 --dmg path/to/Outrein.dmg
 *   node scripts/update-cask.mjs 0.6.0 --sums path/to/SHA256SUMS.txt
 */
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
export const CASK_PATH = join(root, "packaging/homebrew/Casks/outrein.rb");

export function sha256File(path) {
  return createHash("sha256").update(readFileSync(path)).digest("hex");
}

/** The Outrein.dmg line from a SHA256SUMS.txt file. */
export function shaFromSums(text) {
  const line = text.split("\n").find((l) => /\sOutrein\.dmg\s*$/.test(l) || l.trim().endsWith(" Outrein.dmg") || l.trim().endsWith("Outrein.dmg"));
  const sha = line?.trim().split(/\s+/)[0];
  if (!sha || !/^[0-9a-f]{64}$/.test(sha)) throw new Error("SHA256SUMS.txt has no Outrein.dmg line");
  return sha;
}

export function renderCask(version, sha256) {
  if (!/^\d+\.\d+\.\d+$/.test(version)) throw new Error(`"${version}" is not a version like 0.6.0`);
  if (!/^[0-9a-f]{64}$/.test(sha256)) throw new Error("sha256 must be 64 hex characters");
  return `cask "outrein" do
  version "${version}"
  sha256 "${sha256}"

  url "https://github.com/mrlynn/outrein/releases/download/v#{version}/Outrein.dmg"
  name "Outrein"
  desc "Private local chat with open models on your Mac"
  homepage "https://github.com/mrlynn/outrein"

  livecheck do
    url :url
    strategy :github_latest
  end

  depends_on macos: :ventura

  app "Outrein.app"
  binary "\#{appdir}/Outrein.app/Contents/MacOS/outrein"

  zap trash: "~/Library/Application Support/com.outrein.app"

  caveats <<~EOS
    Until Outrein is signed with an Apple Developer ID, macOS may say it
    cannot check the app. Open Outrein once and click Done, then go to
    System Settings › Privacy & Security and click Open Anyway.
  EOS
end
`;
}

export function writeCask(version, sha256, path = CASK_PATH) {
  writeFileSync(path, renderCask(version, sha256));
}

function parse(argv) {
  const version = argv[0];
  if (!version) throw new Error("Usage: node scripts/update-cask.mjs VERSION SHA256 | VERSION --dmg FILE");
  if (argv[1] === "--dmg") {
    if (!argv[2]) throw new Error("Pass the .dmg path after --dmg");
    return { version, sha256: sha256File(argv[2]) };
  }
  if (argv[1] === "--sums") {
    if (!argv[2]) throw new Error("Pass the SHA256SUMS.txt path after --sums");
    return { version, sha256: shaFromSums(readFileSync(argv[2], "utf8")) };
  }
  if (!argv[1]) throw new Error("Pass the sha256, --dmg FILE, or --sums FILE");
  return { version, sha256: argv[1] };
}

const entry = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (entry) {
  try {
    const { version, sha256 } = parse(process.argv.slice(2));
    writeCask(version, sha256);
    console.log(`Updated ${CASK_PATH} to ${version} ${sha256}`);
  } catch (e) {
    console.error(e instanceof Error ? e.message : e);
    process.exit(1);
  }
}
