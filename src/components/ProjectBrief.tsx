import { useEffect, useState } from "react";
import { Box, InputBase, Typography } from "@mui/material";
import { api } from "../api";

interface Props {
  projectId: string;
  /** Changes when the brief may have changed elsewhere (a plan, a save). */
  version: string;
  /** A fixed brief for the preview and tests; edits stay local. */
  fixture?: string;
}

/**
 * The brief: what every chat in the project reads first. It's a wiki page
 * (`pages/brief.md`), so chats and Sleep keep it current too; here the person
 * reads and edits it.
 */
export function ProjectBrief({ projectId, version, fixture }: Props) {
  const [text, setText] = useState(fixture ?? "");
  const [saved, setSaved] = useState(fixture ?? "");
  const [loaded, setLoaded] = useState(fixture !== undefined);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture !== undefined) {
      setText(fixture);
      setSaved(fixture);
      setLoaded(true);
      return;
    }
    let live = true;
    api
      .getBrief(projectId)
      .then((t) => {
        if (!live) return;
        setText(t);
        setSaved(t);
        setLoaded(true);
      })
      .catch((e: unknown) => live && setError(String(e).replace(/^Error: /, "")));
    return () => {
      live = false;
    };
  }, [projectId, version, fixture]);

  const save = async () => {
    if (text === saved) return;
    if (fixture !== undefined) {
      setSaved(text);
      return;
    }
    try {
      await api.saveBrief(projectId, text);
      setSaved(text);
      setError(null);
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    }
  };

  return (
    <Box component="section" aria-label="Brief" sx={{ p: 1.75, borderRadius: "12px", border: "0.5px solid var(--oh-separator)", bgcolor: "var(--oh-content)" }}>
      <Typography component="h2" sx={{ fontSize: 13, fontWeight: 650, mb: 0.25 }}>
        Brief
      </Typography>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
        Status, key facts and decisions. Every chat reads it first, and chats and Sleep keep it current.
      </Typography>
      <InputBase
        multiline
        minRows={4}
        maxRows={18}
        value={text}
        disabled={!loaded}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => void save()}
        placeholder={loaded ? "Nothing yet. Write what every chat should know, or add a goal and let the project suggest a start." : "Loading…"}
        inputProps={{ "aria-label": "Project brief" }}
        sx={{
          width: "100%",
          fontSize: 12.5,
          lineHeight: 1.5,
          fontFamily: "var(--oh-mono)",
          p: 1,
          borderRadius: "8px",
          bgcolor: "var(--oh-fill)",
          "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1, fontFamily: "var(--oh-font, inherit)" },
        }}
      />
      {error && (
        <Typography role="alert" sx={{ mt: 0.75, fontSize: 12, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
