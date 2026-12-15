import type { HighlighterCore, LanguageInput } from "shiki/core";

/**
 * Syntax highlighting for code blocks. Shiki loads on first use, with the
 * JavaScript regex engine (no WebAssembly) and only the languages people
 * paste most, each in its own chunk.
 */
const LANGS: Record<string, () => Promise<{ default: LanguageInput }>> = {
  bash: () => import("shiki/langs/bash.mjs"),
  c: () => import("shiki/langs/c.mjs"),
  cpp: () => import("shiki/langs/cpp.mjs"),
  csharp: () => import("shiki/langs/csharp.mjs"),
  css: () => import("shiki/langs/css.mjs"),
  diff: () => import("shiki/langs/diff.mjs"),
  dockerfile: () => import("shiki/langs/dockerfile.mjs"),
  go: () => import("shiki/langs/go.mjs"),
  html: () => import("shiki/langs/html.mjs"),
  java: () => import("shiki/langs/java.mjs"),
  javascript: () => import("shiki/langs/javascript.mjs"),
  json: () => import("shiki/langs/json.mjs"),
  jsx: () => import("shiki/langs/jsx.mjs"),
  kotlin: () => import("shiki/langs/kotlin.mjs"),
  lua: () => import("shiki/langs/lua.mjs"),
  markdown: () => import("shiki/langs/markdown.mjs"),
  php: () => import("shiki/langs/php.mjs"),
  python: () => import("shiki/langs/python.mjs"),
  ruby: () => import("shiki/langs/ruby.mjs"),
  rust: () => import("shiki/langs/rust.mjs"),
  sql: () => import("shiki/langs/sql.mjs"),
  swift: () => import("shiki/langs/swift.mjs"),
  toml: () => import("shiki/langs/toml.mjs"),
  tsx: () => import("shiki/langs/tsx.mjs"),
  typescript: () => import("shiki/langs/typescript.mjs"),
  xml: () => import("shiki/langs/xml.mjs"),
  yaml: () => import("shiki/langs/yaml.mjs"),
};

const ALIASES: Record<string, string> = {
  sh: "bash",
  shell: "bash",
  shellscript: "bash",
  zsh: "bash",
  console: "bash",
  "c++": "cpp",
  cs: "csharp",
  "c#": "csharp",
  docker: "dockerfile",
  golang: "go",
  js: "javascript",
  mjs: "javascript",
  cjs: "javascript",
  kt: "kotlin",
  md: "markdown",
  py: "python",
  python3: "python",
  rb: "ruby",
  rs: "rust",
  ts: "typescript",
  mts: "typescript",
  yml: "yaml",
  svg: "xml",
  patch: "diff",
};

/** The language Shiki knows a fence label by, or null when it isn't bundled. */
export function resolveLang(label: string | undefined): string | null {
  if (!label) return null;
  const key = label.toLowerCase();
  const name = ALIASES[key] ?? key;
  return name in LANGS ? name : null;
}

/**
 * The engraved look's code colours: GitHub's themes with their hues pulled toward
 * the app's inks (evergreen strings, brick keywords, slate numbers), so code sits
 * on the sea-glass paper without the stock blue and red.
 */
const LIGHT_INK: Record<string, string> = {
  "#24292e": "#0f1d24", // text
  "#005cc5": "#2d5f8a", // constants, numbers
  "#032f62": "#1d6b50", // strings
  "#22863a": "#1d6b50", // tags, inserted
  "#d73a49": "#a3402e", // keywords
  "#b31d28": "#a3402e", // invalid, deleted
  "#6f42c1": "#5b4a8f", // functions
  "#e36209": "#9a5a12", // parameters
  "#6a737d": "#7b8b8c", // comments
  "#586069": "#4b5e63",
};
const DARK_INK: Record<string, string> = {
  "#e1e4e8": "#e4efec",
  "#79b8ff": "#8fbbe0",
  "#9ecbff": "#9fd8bf",
  "#dbedff": "#9fd8bf",
  "#85e89d": "#8fd1bd",
  "#f97583": "#ef8a7a",
  "#fdaeb7": "#ef8a7a",
  "#b392f0": "#bba7e8",
  "#ffab70": "#e5b07a",
  "#6a737d": "#6f8582",
  "#d1d5da": "#9fb3af",
};

/** A copy of a Shiki theme under a new name, with its colours swapped through `ink`. */
export function inkTheme<T extends object>(theme: T, name: string, ink: Record<string, string>): T {
  const json = JSON.stringify(theme).replace(/#[0-9a-fA-F]{6}\b/g, (hex) => ink[hex.toLowerCase()] ?? hex);
  return { ...(JSON.parse(json) as T), name };
}

let highlighter: Promise<HighlighterCore> | null = null;
const loading = new Map<string, Promise<void>>();

function getHighlighter(): Promise<HighlighterCore> {
  highlighter ??= (async () => {
    const [{ createHighlighterCore }, { createJavaScriptRegexEngine }, light, dark] = await Promise.all([
      import("shiki/core"),
      import("shiki/engine/javascript"),
      import("shiki/themes/github-light.mjs"),
      import("shiki/themes/github-dark.mjs"),
    ]);
    return createHighlighterCore({
      themes: [inkTheme(light.default, "oh-light", LIGHT_INK), inkTheme(dark.default, "oh-dark", DARK_INK)],
      langs: [],
      engine: createJavaScriptRegexEngine(),
    });
  })();
  return highlighter;
}

/**
 * Highlighted HTML for a code block, or null when the language isn't one we
 * load. Colours for both appearances are in the HTML; CSS picks one.
 */
export async function highlight(code: string, label: string | undefined): Promise<string | null> {
  const lang = resolveLang(label);
  if (!lang) return null;
  const hl = await getHighlighter();
  if (!hl.getLoadedLanguages().includes(lang)) {
    let pending = loading.get(lang);
    if (!pending) {
      pending = LANGS[lang]().then((mod) => hl.loadLanguage(mod.default));
      loading.set(lang, pending);
    }
    await pending;
  }
  return hl.codeToHtml(code, {
    lang,
    themes: { light: "oh-light", dark: "oh-dark" },
    defaultColor: "light",
  });
}
