import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { Box, Typography, useColorScheme } from "@mui/material";
import { highlight, resolveLang } from "./highlight";
import { renderMermaid } from "./mermaid";
import { kindOf, svgUrl, worthAPanel } from "../ui/artifacts";

/** True while the reply around a code block is still streaming. */
export const StreamingContext = createContext(false);

/**
 * Opens a code block in the artifacts panel. Null where there is no panel
 * (and inside the panel itself), so the block shows no Open button.
 */
export const ArtifactContext = createContext<((code: string, lang?: string) => void) | null>(null);

const isDark = () => document.documentElement.getAttribute("data-oh-scheme") === "dark";

interface Props {
  code: string;
  lang?: string;
  /** The copy button for the header. */
  copy: ReactNode;
  /** The plain block, shown until highlighting is ready and when it fails. */
  children: ReactNode;
  /** Always shows the code, for places that draw it elsewhere. */
  plain?: boolean;
}

const headerSx = {
  display: "flex",
  alignItems: "center",
  pl: 1.5,
  pr: 0.5,
  height: 28,
  gap: 0.5,
  borderBottom: "0.5px solid var(--oh-separator)",
} as const;

const toggleSx = {
  all: "unset",
  cursor: "pointer",
  fontSize: 12,
  px: 0.75,
  borderRadius: "5px",
  color: "var(--oh-label-2)",
  "&:hover": { bgcolor: "var(--oh-fill)", color: "var(--oh-label)" },
  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
} as const;

/**
 * A fenced code block: a header with its language and Copy, then the code.
 * Highlighting waits until the reply has finished streaming, so a growing
 * block is not re-highlighted on every chunk. ```mermaid blocks and SVG draw.
 */
export function CodeBlock({ code, lang, copy, children, plain = false }: Props) {
  const streaming = useContext(StreamingContext);
  const openArtifact = useContext(ArtifactContext);
  const mermaid = lang?.toLowerCase() === "mermaid";
  const [html, setHtml] = useState<string | null>(null);
  const [svg, setSvg] = useState<string | null>(null);
  const [diagramError, setDiagramError] = useState<string | null>(null);
  const [showCode, setShowCode] = useState(false);
  const [badDrawing, setBadDrawing] = useState(false);
  useEffect(() => setBadDrawing(false), [code]);

  useEffect(() => {
    if (streaming || mermaid || !resolveLang(lang)) return;
    let live = true;
    highlight(code, lang)
      .then((out) => live && setHtml(out))
      .catch(() => live && setHtml(null));
    return () => {
      live = false;
    };
  }, [code, lang, streaming, mermaid]);

  // Re-draw diagrams when the app switches between light and dark.
  const { colorScheme } = useColorScheme();
  const dark = colorScheme ? colorScheme === "dark" : isDark();
  useEffect(() => {
    if (streaming || !mermaid) return;
    let live = true;
    setDiagramError(null);
    renderMermaid(code, dark)
      .then((out) => live && setSvg(out))
      .catch((e: unknown) => {
        if (!live) return;
        setSvg(null);
        setDiagramError(e instanceof Error ? e.message.split("\n")[0] : String(e));
      });
    return () => {
      live = false;
    };
  }, [code, streaming, mermaid, dark]);

  const diagram = mermaid && svg && !showCode;
  const drawable = !plain && !streaming && !badDrawing && /<\/svg>\s*$/i.test(code) && kindOf({ lang }, code) === "svg";
  return (
    <Box
      sx={{
        my: 1.5,
        borderRadius: "8px",
        bgcolor: "var(--oh-code)",
        boxShadow: "inset 0 0 0 0.5px var(--oh-separator)",
        overflow: "hidden",
      }}
    >
      <Box sx={headerSx}>
        <Typography variant="caption" sx={{ color: "var(--oh-label-2)", flex: 1 }}>
          {mermaid ? "Diagram" : (lang ?? "Code")}
          {diagramError && (
            <Box component="span" sx={{ ml: 1, color: "var(--oh-orange)" }}>
              Couldn't draw it: {diagramError}
            </Box>
          )}
        </Typography>
        {mermaid && svg && (
          <Box component="button" type="button" onClick={() => setShowCode((v) => !v)} sx={toggleSx}>
            {showCode ? "Show diagram" : "Show code"}
          </Box>
        )}
        {drawable && (
          <Box component="button" type="button" onClick={() => setShowCode((v) => !v)} sx={toggleSx}>
            {showCode ? "Show drawing" : "Show code"}
          </Box>
        )}
        {openArtifact && !streaming && worthAPanel(code, lang) && (
          <Box
            component="button"
            type="button"
            aria-label="Open in panel"
            title="Open in the side panel"
            onClick={() => openArtifact(code, lang)}
            sx={toggleSx}
          >
            Open
          </Box>
        )}
        {copy}
      </Box>
      {diagram ? (
        <Box
          role="img"
          aria-label="Diagram"
          className="oh-mermaid"
          sx={{ p: 1.5, overflowX: "auto", display: "flex", justifyContent: "center", "& svg": { maxWidth: "100%", height: "auto" } }}
          dangerouslySetInnerHTML={{ __html: svg }}
        />
      ) : drawable && !showCode ? (
        <Box sx={{ p: 1.5, display: "flex", justifyContent: "center", bgcolor: "var(--oh-content)" }}>
          <Box
            component="img"
            src={svgUrl(code)}
            alt="SVG drawing"
            onError={() => setBadDrawing(true)}
            sx={{ maxWidth: "100%", maxHeight: 420 }}
          />
        </Box>
      ) : html ? (
        <Box
          className="oh-shiki"
          sx={{ "& pre": { m: 0, p: 1.5, overflowX: "auto", fontSize: 13, lineHeight: 1.55 } }}
          dangerouslySetInnerHTML={{ __html: html }}
        />
      ) : (
        <Box component="pre" sx={{ m: 0, p: 1.5, overflowX: "auto", fontSize: 13, lineHeight: 1.55 }}>
          {children}
        </Box>
      )}
    </Box>
  );
}
