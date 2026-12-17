import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Box, Button, InputBase, Typography } from "@mui/material";
import EditIcon from "@mui/icons-material/EditOutlined";
import { MarkdownText } from "./MessageBubble";
import { api } from "../api";
import { CARD_SX, CARD_TITLE_SX } from "../ui/surfaces";

interface Props {
  projectId: string;
  /** Changes when the brief may have changed elsewhere (a plan, a save). */
  version: string;
  /** A fixed brief for the preview and tests; edits stay local. */
  fixture?: string;
  /** Shows at most this many pixels until "Show all"; the whole brief when left out. */
  clamp?: number;
}

/**
 * The brief: what every chat in the project reads first. It's a wiki page
 * (`pages/brief.md`), so chats and Sleep keep it current too; here the person
 * reads and edits it.
 */
export function ProjectBrief({ projectId, version, fixture, clamp }: Props) {
  const [editing, setEditing] = useState(false);
  const [expanded, setExpanded] = useState(false);
  const [overflows, setOverflows] = useState(false);
  const body = useRef<HTMLDivElement>(null);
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

  useLayoutEffect(() => {
    const el = body.current;
    if (!el || !clamp) return;
    setOverflows(el.scrollHeight > clamp + 8);
  }, [saved, clamp, editing, loaded]);

  const empty = loaded && !saved.trim();
  return (
    <Box component="section" aria-label="Brief" sx={CARD_SX}>
      <Box sx={{ display: "flex", alignItems: "center", mb: 0.25 }}>
        <Typography component="h2" sx={{ ...CARD_TITLE_SX, flex: 1 }}>
          Brief
        </Typography>
        {!editing && loaded && (
          <Button size="small" startIcon={<EditIcon />} onClick={() => setEditing(true)} aria-label="Edit brief">
            Edit
          </Button>
        )}
      </Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
        {clamp ? "Every chat reads this first. Chats and Sleep keep it current." : "Status, key facts and decisions. Every chat reads it first, and chats and Sleep keep it current."}
      </Typography>
      {editing ? (
        <>
          <InputBase
            multiline
            autoFocus
            minRows={6}
            maxRows={24}
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder="Write what every chat should know, or add a goal and let the project suggest a start."
            inputProps={{ "aria-label": "Project brief" }}
            sx={{
              width: "100%",
              fontSize: 13,
              lineHeight: 1.5,
              fontFamily: "var(--oh-mono)",
              p: 1,
              borderRadius: "8px",
              bgcolor: "var(--oh-fill)",
              "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1, fontFamily: "var(--oh-font, inherit)" },
            }}
          />
          <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 0.5, mt: 0.75 }}>
            <Button
              size="small"
              onClick={() => {
                setText(saved);
                setEditing(false);
              }}
            >
              Cancel
            </Button>
            <Button
              size="small"
              variant="contained"
              disableElevation
              onClick={() => {
                void save();
                setEditing(false);
              }}
            >
              Save
            </Button>
          </Box>
        </>
      ) : !loaded ? (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>Loading…</Typography>
      ) : empty ? (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)", lineHeight: 1.45 }}>
          Nothing yet. Write what every chat should know, or add a goal and let the project suggest a start.
        </Typography>
      ) : (
        <>
          <Box
            ref={body}
            sx={{
              position: "relative",
              maxHeight: clamp && !expanded ? clamp : "none",
              overflow: "hidden",
              "& .selectable": { fontSize: 13.5, lineHeight: 1.5 },
              "& h1": { fontSize: "16px !important", mt: "0 !important" },
              "& h2": { fontSize: "11.5px !important", fontWeight: 600, letterSpacing: "0.12em", textTransform: "uppercase", color: "var(--oh-accent)", mt: "14px !important", mb: "4px !important" },
              "& h3": { fontSize: "14px !important" },
              "& ul, & ol": { pl: "18px !important", my: "4px !important" },
              "& p": { my: "4px !important" },
              "&::after":
                clamp && !expanded && overflows
                  ? { content: '""', position: "absolute", left: 0, right: 0, bottom: 0, height: 48, background: "linear-gradient(to bottom, transparent, var(--oh-elevated))" }
                  : undefined,
            }}
          >
            <MarkdownText text={saved} />
          </Box>
          {clamp && overflows && (
            <Button size="small" onClick={() => setExpanded((x) => !x)} sx={{ mt: 0.5, ml: -0.75 }}>
              {expanded ? "Show less" : "Show all"}
            </Button>
          )}
        </>
      )}
      {error && (
        <Typography role="alert" sx={{ mt: 0.75, fontSize: 13, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
