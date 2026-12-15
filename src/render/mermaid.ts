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
    // The "base" theme takes our inks: sea-glass nodes, evergreen lines.
    mermaid.initialize({
      startOnLoad: false,
      securityLevel: "strict",
      theme: "base",
      fontFamily: "inherit",
      themeVariables: dark
        ? {
            darkMode: true,
            background: "#142120",
            primaryColor: "#172322",
            primaryBorderColor: "#5cc4a6",
            primaryTextColor: "#e4efec",
            secondaryColor: "#1d2d2b",
            tertiaryColor: "#0f1817",
            lineColor: "#9fb3af",
            textColor: "#e4efec",
            edgeLabelBackground: "#142120",
          }
        : {
            background: "#eaf2f1",
            primaryColor: "#ffffff",
            primaryBorderColor: "#0b6650",
            primaryTextColor: "#0f1d24",
            secondaryColor: "#e1ecec",
            tertiaryColor: "#f4f9f9",
            lineColor: "#4b5e63",
            textColor: "#0f1d24",
            edgeLabelBackground: "#eaf2f1",
          },
    });
    theme = want;
  }
  counter += 1;
  const { svg } = await mermaid.render(`oh-mermaid-${counter}`, code);
  return svg;
}
