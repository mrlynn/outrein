// Runs Tauri for the phone app: `npm run mobile -- ios dev`.
//
// Xcode runs its build step without the shell's PATH, so it finds neither npm
// nor Rust, and Homebrew's Rust can't build for a phone. This puts the folders
// they are in first, both here and in the Xcode project Tauri generates.
//
// That project isn't in git. It is made from mobile/src-tauri/ios/project.yml,
// and made again here when that file or tauri.conf.json has changed since.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const mobile = join(dirname(fileURLToPath(import.meta.url)), "..", "mobile");
const apple = join(mobile, "src-tauri", "gen", "apple");
/** What the project is made from: our template, and the version and name that go in it. */
const made = ["ios/project.yml", "tauri.conf.json"].map((f) => join(mobile, "src-tauri", f));
const source = () => made.map((f) => readFileSync(f, "utf8")).join("\n");
/** Beside the project, so it goes when that is deleted. */
const stamp = join(apple, ".outrein-template");

/** The project file with these folders in front of the build step's PATH. */
export function withFolders(project, folders) {
  const line = `export PATH=\\"${folders.join(":")}:$PATH\\"\\n`;
  return project.replace(/(shellScript = ")(?:export PATH=\\"[^"]*\\"\\n)?(npm run -- tauri )/g, (_, a, b) => a + line + b);
}

/** Which source a project was made from. */
export const printOf = (source) => createHash("sha256").update(source).digest("hex").slice(0, 16);

/** The signing team that was picked in Xcode, which a new project would forget. */
export const teamOf = (project) => project.match(/DEVELOPMENT_TEAM = "?([A-Z0-9]{10})"?;/)?.[1];

/** The project files of this computer: one, once it is made. */
const projects = () =>
  !existsSync(apple) ? [] : readdirSync(apple).filter((n) => n.endsWith(".xcodeproj")).map((n) => join(apple, n, "project.pbxproj")).filter((f) => existsSync(f));

/** Whether the project on this computer comes from an older source, or from none. */
const outdated = () => existsSync(apple) && (!existsSync(stamp) || readFileSync(stamp, "utf8") !== printOf(source()));

function teachXcode(folders) {
  for (const file of projects()) {
    const before = readFileSync(file, "utf8");
    const after = withFolders(before, folders);
    if (after !== before) writeFileSync(file, after);
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const folders = [join(homedir(), ".cargo", "bin"), dirname(process.execPath)].filter((f) => existsSync(f));
  const env = { ...process.env, PATH: [...folders, process.env.PATH].join(delimiter) };
  const tauri = (args) => {
    const init = args[0] === "ios" && args[1] === "init";
    const team = init && projects().map((f) => teamOf(readFileSync(f, "utf8"))).find(Boolean);
    const { status } = spawnSync("tauri", args, { cwd: mobile, stdio: "inherit", env: team ? { APPLE_DEVELOPMENT_TEAM: team, ...env } : env });
    if (init && status === 0) writeFileSync(stamp, printOf(source()));
    // `ios init` has just made the project.
    teachXcode(folders);
    return status ?? 1;
  };
  const args = process.argv.slice(2);
  const making = args[0] === "ios" && args[1] !== "init" && outdated();
  if (making) console.log("The Xcode project has changed. Making it again.");
  const failed = making ? tauri(["ios", "init", "--ci"]) : 0;
  if (failed) process.exit(failed);
  teachXcode(folders);
  process.exit(tauri(args));
}
