import { useEffect, useMemo, useState } from "react";
import { Box, Button, IconButton, InputBase, MenuItem, TextField, Tooltip, Typography } from "@mui/material";
import DeleteIcon from "@mui/icons-material/DeleteOutlineRounded";
import PinIcon from "@mui/icons-material/PushPinOutlined";
import PinOnIcon from "@mui/icons-material/PushPinRounded";
import { api, type Memory, type Project } from "../api";
import { EmptyState } from "./design";
import { Page } from "./learn";
import { cssVar, typeScale } from "../design/tokens";
import { formatWhen } from "../ui/format";

export function MemoryView({
  fixture,
  projects: projectsProp,
  highlightId,
  startEditingScope,
}: {
  fixture?: Memory[];
  projects?: Project[];
  highlightId?: string | null;
  startEditingScope?: string | null;
}) {
  const [memories, setMemories] = useState<Memory[]>(fixture ?? []);
  const [projects, setProjects] = useState<Project[]>(projectsProp ?? []);
  const [query, setQuery] = useState("");
  const [scopeEdit, setScopeEdit] = useState<string | null>(startEditingScope ?? null);
  const [error, setError] = useState<string | null>(null);

  const reload = () =>
    api
      .listMemories()
      .then(setMemories)
      .catch((e) => setError(String(e)));

  useEffect(() => {
    if (fixture) return;
    void reload();
    api.listProjects().then(setProjects).catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const shown = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return memories;
    return memories.filter((m) => m.text.toLowerCase().includes(q) || (m.sourceLabel ?? "").toLowerCase().includes(q));
  }, [memories, query]);

  const act = (p: Promise<unknown>) =>
    p
      .then(() => {
        setError(null);
        return fixture ? undefined : reload();
      })
      .catch((e) => setError(String(e)));

  return (
    <Page title="Memory" subtitle="Facts Outrein keeps for later chats. Edit, pin, or scope any of them.">
      <InputBase
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Search memories"
        inputProps={{ "aria-label": "Search memories" }}
        sx={{
          width: "100%",
          maxWidth: 420,
          mb: 2,
          px: 1.25,
          py: 0.75,
          fontSize: typeScale.body,
          borderRadius: "10px",
          border: `0.5px solid ${cssVar.separator}`,
          bgcolor: cssVar.content,
        }}
      />
      {error && (
        <Typography role="alert" sx={{ mb: 1.5, fontSize: typeScale.small, color: cssVar.red }}>
          {error}
        </Typography>
      )}
      {shown.length === 0 ? (
        <EmptyState title="No memories yet" body="Add one in Settings › Memory, or approve one when a model suggests it." />
      ) : (
        <Box role="list" aria-label="Memories">
          {shown.map((m) => (
            <Box
              key={m.id}
              role="listitem"
              sx={{
                py: 1.25,
                borderBottom: `0.5px solid ${cssVar.separator}`,
                bgcolor: highlightId === m.id ? cssVar.accentSoft : "transparent",
              }}
            >
              <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
                <InputBase
                  defaultValue={m.text}
                  onBlur={(e) => {
                    const text = e.target.value.trim();
                    if (text && text !== m.text) {
                      if (fixture) setMemories((all) => all.map((x) => (x.id === m.id ? { ...x, text } : x)));
                      else void act(api.updateMemory(m.id, text));
                    }
                  }}
                  inputProps={{ "aria-label": `Memory: ${m.text}` }}
                  sx={{ flex: 1, fontSize: typeScale.body }}
                />
                <Tooltip title={m.pinned ? "Unpin" : "Pin"}>
                  <IconButton
                    size="small"
                    aria-label={m.pinned ? `Unpin: ${m.text}` : `Pin: ${m.text}`}
                    aria-pressed={!!m.pinned}
                    onClick={() => {
                      if (fixture) setMemories((all) => all.map((x) => (x.id === m.id ? { ...x, pinned: !x.pinned } : x)));
                      else void act(api.pinMemory(m.id, !m.pinned));
                    }}
                  >
                    {m.pinned ? <PinOnIcon sx={{ fontSize: 18 }} /> : <PinIcon sx={{ fontSize: 18 }} />}
                  </IconButton>
                </Tooltip>
                <Tooltip title="Forget">
                  <IconButton
                    size="small"
                    aria-label={`Forget: ${m.text}`}
                    onClick={() => {
                      if (fixture) setMemories((all) => all.filter((x) => x.id !== m.id));
                      else void act(api.deleteMemory(m.id));
                    }}
                  >
                    <DeleteIcon sx={{ fontSize: 18 }} />
                  </IconButton>
                </Tooltip>
              </Box>
              <Typography sx={{ fontSize: typeScale.caption, color: cssVar.label3, mt: 0.5 }}>
                {m.sourceLabel ?? (m.conversationId ? "A chat" : "Added by you")}
                {" · "}
                {formatWhen(m.createdAt)}
                {m.lastUsedAt ? ` · last used ${formatWhen(m.lastUsedAt)}` : " · not used yet"}
              </Typography>
              {scopeEdit === m.id ? (
                <TextField
                  select
                  size="small"
                  label="Scope"
                  value={m.projectId ?? ""}
                  onChange={(e) => {
                    const projectId = e.target.value || null;
                    if (fixture) {
                      setMemories((all) => all.map((x) => (x.id === m.id ? { ...x, projectId } : x)));
                    } else {
                      void act(api.scopeMemory(m.id, projectId));
                    }
                    setScopeEdit(null);
                  }}
                  sx={{ mt: 1, minWidth: 220 }}
                >
                  <MenuItem value="">Everywhere</MenuItem>
                  {projects.map((p) => (
                    <MenuItem key={p.id} value={p.id}>
                      {p.name}
                    </MenuItem>
                  ))}
                </TextField>
              ) : (
                <Button size="small" onClick={() => setScopeEdit(m.id)} sx={{ mt: 0.5, ml: -0.75 }}>
                  {m.projectId ? projects.find((p) => p.id === m.projectId)?.name ?? "This project" : "Everywhere"}
                </Button>
              )}
            </Box>
          ))}
        </Box>
      )}
    </Page>
  );
}
