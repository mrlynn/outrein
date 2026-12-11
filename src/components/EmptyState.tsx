import { Box, Typography } from "@mui/material";
import { formatBytes, modelFitLabel, type ModelEntry } from "../api";

interface Props {
  model: ModelEntry | undefined;
  workspace: string | null;
  useTools: boolean;
  onSuggest: (text: string) => void;
}

const folderPrompts = [
  "Summarize what's in this folder",
  "Find the TODOs in this project and group them",
  "Write a README for this folder",
];
const toolPrompts = [
  "Fetch the Hacker News front page and pick three stories worth reading",
  "What's the newest stable version of Rust? Check the web",
  "Explain how attention works, then quiz me",
];
const chatPrompts = [
  "Explain how attention works, then quiz me",
  "Write a shell one-liner that finds the ten largest files here",
  "Help me name a command-line tool for syncing dotfiles",
];

/** A new chat introduces the model you're about to talk to. */
export function EmptyState({ model, workspace, useTools, onSuggest }: Props) {
  const prompts = workspace && useTools ? folderPrompts : useTools ? toolPrompts : chatPrompts;
  const details = model
    ? [
        model.backendName,
        model.parameterSize ? `${model.parameterSize} parameters` : null,
        model.size ? formatBytes(model.size) : null,
        model.loaded ? "Loaded" : null,
        modelFitLabel(model.fit),
      ].filter(Boolean)
    : [];
  return (
    <Box sx={{ maxWidth: 560, mx: "auto", pt: "12vh", px: 1 }}>
      <Typography
        component="h1"
        sx={{
          fontSize: 34,
          fontWeight: 700,
          letterSpacing: -0.4,
          lineHeight: 1.1,
          wordBreak: "break-word",
          color: model ? "var(--oh-label)" : "var(--oh-label-3)",
        }}
      >
        {model?.name ?? "No model yet"}
      </Typography>
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1.5, mt: 1, color: "var(--oh-label-2)" }}>
        {model ? (
          details.map((d) => (
            <Typography key={d} sx={{ fontSize: 13 }}>
              {d}
            </Typography>
          ))
        ) : (
          <Typography sx={{ fontSize: 13 }}>
            Start Ollama, LM Studio or an MLX server, then choose a model from the toolbar.
          </Typography>
        )}
      </Box>
      {model && (
        <>
          <Typography sx={{ mt: 5, mb: 1, fontSize: 12, color: "var(--oh-label-2)" }}>
            {workspace && useTools
              ? "It can read and change files in this folder. Tools set to Ask wait for your OK first."
              : useTools
                ? "Tools are on, so it can fetch pages and use your MCP servers. Add a workspace to let it work with files."
                : "Tools are off, so it can only talk."}
          </Typography>
          <Box sx={{ display: "flex", flexDirection: "column", gap: 0.5 }}>
            {prompts.map((p) => (
              <Box
                key={p}
                component="button"
                type="button"
                onClick={() => onSuggest(p)}
                sx={{
                  all: "unset",
                  px: 1.5,
                  py: 1,
                  borderRadius: "8px",
                  fontSize: 13,
                  color: "var(--oh-label)",
                  boxShadow: "inset 0 0 0 0.5px var(--oh-separator)",
                  "&:hover": { bgcolor: "var(--oh-fill)" },
                  "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                }}
              >
                {p}
              </Box>
            ))}
          </Box>
        </>
      )}
    </Box>
  );
}
