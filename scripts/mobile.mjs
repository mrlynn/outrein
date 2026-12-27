// Runs Tauri for the phone app: `npm run mobile -- ios dev`.
//
// Xcode runs its build step without the shell's PATH, so it finds neither npm
// nor Rust, and Homebrew's Rust can't build for a phone. This puts the folders
// they are in first, both here and in the Xcode project Tauri generates. The
// project also learns to link what the connection to the Mac needs.
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { delimiter, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const mobile = join(dirname(fileURLToPath(import.meta.url)), "..", "mobile");
const apple = join(mobile, "src-tauri", "gen", "apple");

/** The project file with these folders in front of the build step's PATH. */
export function withFolders(project, folders) {
  const line = `export PATH=\\"${folders.join(":")}:$PATH\\"\\n`;
  return project.replace(/(shellScript = ")(?:export PATH=\\"[^"]*\\"\\n)?(npm run -- tauri )/g, (_, a, b) => a + line + b);
}

/** The project file, linking what iroh looks up the network with. Tauri doesn't know about it. */
export function withNetwork(project) {
  if (project.includes("SystemConfiguration")) return project;
  return project.replace(/^([ \t]*)PRODUCT_BUNDLE_IDENTIFIER = /gm, (line, tabs) =>
    `${tabs}OTHER_LDFLAGS = "$(inherited) -framework SystemConfiguration -lresolv";\n${line}`);
}

function teachXcode(folders) {
  if (!existsSync(apple)) return;
  for (const name of readdirSync(apple).filter((n) => n.endsWith(".xcodeproj"))) {
    const file = join(apple, name, "project.pbxproj");
    if (!existsSync(file)) continue;
    const before = readFileSync(file, "utf8");
    const after = withNetwork(withFolders(before, folders));
    if (after !== before) writeFileSync(file, after);
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const folders = [join(homedir(), ".cargo", "bin"), dirname(process.execPath)].filter((f) => existsSync(f));
  teachXcode(folders);
  const { status } = spawnSync("tauri", process.argv.slice(2), {
    cwd: mobile,
    stdio: "inherit",
    env: { ...process.env, PATH: [...folders, process.env.PATH].join(delimiter) },
  });
  // `ios init` has just made the project.
  teachXcode(folders);
  process.exit(status ?? 1);
}
