/**
 * Mermaid diagrams from ```mermaid fences. Mermaid is large, so it loads the
 * first time a chat shows a diagram. `strict` keeps scripts and click
 * handlers out of the SVG.
 */
let ready: Promise<typeof import("mermaid").default> | null = null;
let theme: "default" | "dark" | null = null;
let counter = 0;

export async function renderMermaid(code: string, dark: boolean): Promise<string> {
  ready ??= import("mermaid").then((mod) => mod.default);
  const mermaid = await ready;
  const want = dark ? "dark" : "default";
  if (theme !== want) {
    mermaid.initialize({ startOnLoad: false, securityLevel: "strict", theme: want, fontFamily: "inherit" });
    theme = want;
  }
  counter += 1;
  const { svg } = await mermaid.render(`oh-mermaid-${counter}`, code);
  return svg;
}
