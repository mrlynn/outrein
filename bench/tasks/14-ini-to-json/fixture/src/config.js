import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { parseIni } from "./ini.js";

const file = fileURLToPath(new URL("../config.ini", import.meta.url));

export function loadConfig() {
  return parseIni(readFileSync(file, "utf8"));
}
