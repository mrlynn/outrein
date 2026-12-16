/** A tiny INI parser: sections, key = value, ; comments. */
export function parseIni(text) {
  const out = {};
  let section = out;
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith(";")) continue;
    const head = line.match(/^\[(.+)\]$/);
    if (head) {
      section = out[head[1]] = {};
      continue;
    }
    const [key, ...rest] = line.split("=");
    let value = rest.join("=").trim();
    if (value === "true" || value === "false") value = value === "true";
    else if (/^\d+$/.test(value)) value = Number(value);
    section[key.trim()] = value;
  }
  return out;
}
