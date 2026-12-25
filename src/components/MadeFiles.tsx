import { useState } from "react";
import { Box, Button } from "@mui/material";
import { ArtifactContext, CodeBlock } from "../render/CodeBlock";
import { baseName, langOf, svgUrl } from "../ui/artifacts";
import { toDataUrl } from "../ui/images";
import type { MadeFile } from "../ui/made";
import { CopyButton, MarkdownText } from "./MessageBubble";
import { FileRow, type FileActions } from "./ToolCallCard";

/** Longer files start cut to this many lines. */
const SHORT_LINES = 24;
/** Not worth a button to show the last few lines. */
const SLACK_LINES = 8;

const pictureSx = {
  display: "block",
  maxWidth: "min(100%, 520px)",
  maxHeight: 520,
  borderRadius: "10px",
  bgcolor: "var(--oh-content)",
  boxShadow: "0 0 0 0.5px var(--oh-separator), 0 2px 10px rgba(0,0,0,0.08)",
} as const;

/** What a turn made, shown under its answer: pictures drawn, texts and code to read. */
export function MadeFiles({ files, actions }: { files: MadeFile[]; actions?: FileActions }) {
  if (!files.length) return null;
  return (
    <Box sx={{ mt: -1, mb: 2.5, display: "flex", flexDirection: "column", gap: 2 }}>
      {files.map((file) => (
        <Box key={file.path} role="group" aria-label={`Made ${baseName(file.path)}`}>
          {file.kind === "image" || file.kind === "svg" ? <Pictures file={file} /> : <Text file={file} />}
          {actions && (
            <Box sx={{ mt: 0.75, mx: -1.25 }}>
              <FileRow file={file.path} actions={actions} />
            </Box>
          )}
        </Box>
      ))}
    </Box>
  );
}

function Pictures({ file }: { file: MadeFile }) {
  const name = baseName(file.path);
  const sources = file.kind === "svg" ? [svgUrl(file.content)] : file.images.map(toDataUrl);
  return (
    <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1.25 }}>
      {sources.map((src, i) => (
        <Box key={i} component="img" src={src} alt={sources.length > 1 ? `${name}, ${i + 1} of ${sources.length}` : name} sx={pictureSx} />
      ))}
    </Box>
  );
}

function Text({ file }: { file: MadeFile }) {
  const [all, setAll] = useState(false);
  const code = file.content.replace(/\n$/, "");
  const lines = code.split("\n");
  const long = lines.length > SHORT_LINES + SLACK_LINES;
  const lang = langOf(file);
  const prose = file.kind === "markdown" || lang === "txt" || lang === "text" || lang === undefined;
  // Prose is cut by height, because cutting Markdown by lines can split a table or a code block.
  const clip = !all && (long || code.length > 3_000);
  return (
    <>
      {prose ? (
        <Box
          sx={{
            position: "relative",
            px: 2,
            py: 1.5,
            borderRadius: "8px",
            bgcolor: "var(--oh-fill)",
            ...(clip && {
              maxHeight: 440,
              overflow: "hidden",
              maskImage: "linear-gradient(#000 calc(100% - 72px), transparent)",
            }),
          }}
        >
          {file.kind === "markdown" ? (
            <MarkdownText text={code} />
          ) : (
            <Box className="selectable" sx={{ fontSize: 16, lineHeight: 1.6, whiteSpace: "pre-wrap", wordBreak: "break-word", pr: 4 }}>
              {code}
            </Box>
          )}
          <Box sx={{ position: "absolute", top: 6, right: 6 }}>
            <CopyButton text={code} label="Copy text" />
          </Box>
        </Box>
      ) : (
        <Box sx={{ "& > div": { my: 0 } }}>
          <ArtifactContext.Provider value={null}>
            <CodeBlock
              code={long && !all ? lines.slice(0, SHORT_LINES).join("\n") : code}
              lang={lang}
              copy={<CopyButton text={code} label="Copy code" />}
              plain
            >
              {long && !all ? lines.slice(0, SHORT_LINES).join("\n") : code}
            </CodeBlock>
          </ArtifactContext.Provider>
        </Box>
      )}
      {(prose ? clip || all : long) && (
        <Button size="small" aria-expanded={all} onClick={() => setAll((v) => !v)} sx={{ mt: 0.5, px: 0.75, minWidth: 0 }}>
          {all ? "Show less" : prose ? "Show all of it" : `Show all ${lines.length} lines`}
        </Button>
      )}
    </>
  );
}
