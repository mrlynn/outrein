/**
 * The bridge between a plugin panel (a sandboxed frame with no network) and
 * the app. The page gets `window.outrein` (also `window.openharness`, its old name) with four calls; each one is a
 * postMessage the app checks here before it does anything:
 *
 * - `theme()`: the app's colours and fonts, also set as CSS variables.
 * - `callTool(name, args)`: one of **this plugin's own** MCP tools, through
 *   Allow / Ask / Deny. No other plugin's tools and no built-in ones.
 * - `insertText(text)`: puts text in the message box. Never sends it.
 * - `workspace()`: the chat's folder path, or null.
 */

/** Colours and type the page may read. */
export const THEME_TOKENS = [
  "--oh-label",
  "--oh-label-2",
  "--oh-label-3",
  "--oh-accent",
  "--oh-accent-soft",
  "--oh-on-accent",
  "--oh-content",
  "--oh-elevated",
  "--oh-fill",
  "--oh-fill-2",
  "--oh-separator",
  "--oh-red",
  "--oh-orange",
  "--oh-green",
  "--oh-font",
  "--oh-mono",
  "--oh-radius-sm",
  "--oh-radius-md",
] as const;

/** Longest text a panel may put in the message box. */
export const MAX_INSERT = 20_000;

export interface PanelTheme {
  dark: boolean;
  tokens: Record<string, string>;
}

/** The app's theme now, read from its stylesheet. */
export function currentTheme(): PanelTheme {
  const root = document.documentElement;
  const css = getComputedStyle(root);
  const tokens: Record<string, string> = {};
  for (const t of THEME_TOKENS) {
    const v = css.getPropertyValue(t).trim();
    if (v) tokens[t] = v;
  }
  const scheme = root.dataset.ohScheme;
  const dark = scheme ? scheme === "dark" : window.matchMedia?.("(prefers-color-scheme: dark)").matches === true;
  return { dark, tokens };
}

const CSP =
  "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; " +
  "media-src data: blob:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'";

/** Kept in the page: it only posts messages and waits for answers. */
const BRIDGE = `(() => {
  let n = 0;
  const waiting = new Map();
  const call = (method, params) => new Promise((resolve, reject) => {
    const id = ++n;
    waiting.set(id, { resolve, reject });
    parent.postMessage({ oh: 1, id, method, params }, "*");
  });
  addEventListener("message", (e) => {
    if (e.source !== parent) return;
    const m = e.data;
    if (!m || m.oh !== 1) return;
    if (m.event === "theme") { applyTheme(m.theme); dispatchEvent(new CustomEvent("outrein:theme", { detail: m.theme })); dispatchEvent(new CustomEvent("openharness:theme", { detail: m.theme })); return; }
    const w = waiting.get(m.id);
    if (!w) return;
    waiting.delete(m.id);
    if ("error" in m) w.reject(new Error(m.error)); else w.resolve(m.result);
  });
  function applyTheme(t) {
    if (!t) return;
    const s = document.documentElement.style;
    for (const [k, v] of Object.entries(t.tokens || {})) s.setProperty(k, v);
    s.colorScheme = t.dark ? "dark" : "light";
  }
  window.outrein = Object.freeze({
    theme: () => call("theme"),
    callTool: (name, args) => call("callTool", { name, args: args ?? {} }),
    insertText: (text) => call("insertText", { text }),
    workspace: () => call("workspace"),
  });
  // The name from before the rename from OpenHarness, for panels written then.
  window.openharness = window.outrein;
})();`;

function themeStyle(theme: PanelTheme): string {
  const vars = Object.entries(theme.tokens)
    .map(([k, v]) => `${k}:${v.replace(/[<>;{}]/g, "")}`)
    .join(";");
  return `<style>:root{${vars};color-scheme:${theme.dark ? "dark" : "light"}}</style>`;
}

/** The page for the frame: the policy, the theme and the bridge go first. */
export function panelDocument(html: string, theme: PanelTheme): string {
  const head = `<meta http-equiv="Content-Security-Policy" content="${CSP}">${themeStyle(theme)}<script>${BRIDGE}</script>`;
  const at = /<head(\s[^>]*)?>/i.exec(html);
  if (at) return html.slice(0, at.index + at[0].length) + head + html.slice(at.index + at[0].length);
  const open = /<html(\s[^>]*)?>/i.exec(html);
  if (open) return html.slice(0, open.index + open[0].length) + `<head>${head}</head>` + html.slice(open.index + open[0].length);
  const doctype = /^\s*<!doctype[^>]*>/i.exec(html);
  if (doctype) return doctype[0] + `<head>${head}</head>` + html.slice(doctype[0].length);
  return `<head>${head}</head>` + html;
}

export interface ToolAnswer {
  ok: boolean;
  output: string;
  needsApproval: boolean;
  tool: string;
}

/** What the app lends a panel. */
export interface BridgeHost {
  theme: () => PanelTheme;
  /** Calls the plugin's own tool. `approved` once the person said yes to an Ask. */
  callTool: (name: string, args: Record<string, unknown>, approved: boolean) => Promise<ToolAnswer>;
  /** Asks the person about a tool set to Ask. Resolves true for Allow once. */
  confirm: (tool: string, args: Record<string, unknown>) => Promise<boolean>;
  insertText: (text: string) => void;
  workspace: () => string | null;
}

/** One request from the page, checked. Throws a message the page sees. */
export async function handleBridge(msg: unknown, host: BridgeHost): Promise<unknown> {
  const m = msg as { method?: unknown; params?: unknown };
  const params = (m.params && typeof m.params === "object" ? m.params : {}) as Record<string, unknown>;
  switch (m.method) {
    case "theme":
      return host.theme();
    case "workspace":
      return host.workspace();
    case "insertText": {
      if (typeof params.text !== "string") throw new Error("insertText needs text");
      if (params.text.length > MAX_INSERT) throw new Error(`insertText takes at most ${MAX_INSERT} characters`);
      host.insertText(params.text);
      return null;
    }
    case "callTool": {
      const name = params.name;
      if (typeof name !== "string" || !/^[\w.-]{1,128}$/.test(name)) throw new Error("callTool needs a tool name");
      const args = params.args ?? {};
      if (typeof args !== "object" || Array.isArray(args) || args === null) throw new Error("callTool arguments must be an object");
      const a = args as Record<string, unknown>;
      let answer = await host.callTool(name, a, false);
      if (answer.needsApproval) {
        if (!(await host.confirm(answer.tool, a))) return { ok: false, output: "You declined this call." };
        answer = await host.callTool(name, a, true);
      }
      return { ok: answer.ok, output: answer.output };
    }
    default:
      throw new Error(`outrein has no ${String(m.method)}`);
  }
}
