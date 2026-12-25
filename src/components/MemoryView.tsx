import { useEffect, useMemo, useRef, useState } from "react";
import { Box, Button, IconButton, InputBase, MenuItem, TextField, Tooltip, Typography } from "@mui/material";
import DeleteIcon from "@mui/icons-material/DeleteOutlineRounded";
import PinIcon from "@mui/icons-material/PushPinOutlined";
import PinOnIcon from "@mui/icons-material/PushPinRounded";
import { api, type Memory, type Project } from "../api";
import { EmptyState, ErrorState, ListRow, LoadingState, SearchField, usePageSearch } from "./design";
import { Page } from "./learn";
import { cssVar, icon, radius, typeScale } from "../design/tokens";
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
  const [ready, setReady] = useState(!!fixture);
  const [query, setQuery] = useState("");
  const [scopeEdit, setScopeEdit] = useState<string | null>(startEditingScope ?? null);
  const [error, setError] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  usePageSearch(searchRef);

  const reload = () =>
    api
      .listMemories()
      .then((next) => {
        setMemories(next);
        setReady(true);
      })
      .catch((e) => {
        setError(String(e).replace(/^Error: /, ""));
        setReady(true);
      });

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
      .catch((e) => setError(String(e).replace(/^Error: /, "")));

  const filtered = !!query.trim();

  return (
    <Page title="Memory" subtitle="Facts Outrein keeps for later chats. Edit, pin, or scope any of them.">
      <SearchField
        value={query}
        onChange={setQuery}
        placeholder="Search memories"
        label="Search memories"
        inputRef={searchRef}
      />
      {error && <ErrorState>{error}</ErrorState>}
      {!ready ? (
        <LoadingState label="Loading memories…" />
      ) : shown.length === 0 ? (
        <EmptyState
          title={filtered ? "No memories match" : "No memories yet"}
          body={
            filtered
              ? "Try another word, or clear the search."
              : "Add one in Settings › Memory, or approve one when a model suggests it."
          }
          scene={filtered ? "search" : "empty"}
        />
      ) : (
        <Box component="ul" aria-label="Memories" data-rows sx={{ listStyle: "none", m: 0, p: 0 }}>
          {shown.map((m) => (
            <ListRow key={m.id} label={m.text}>
              <Box
                sx={{
                  width: "100%",
                  py: 0.25,
                  bgcolor: highlightId === m.id ? cssVar.accentSoft : "transparent",
                  borderRadius: `${radius.sm}px`,
                }}
              >
                <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1 }}>
                  <InputMemory
                    memory={m}
                    onSave={(text) => {
                      if (fixture) setMemories((all) => all.map((x) => (x.id === m.id ? { ...x, text } : x)));
                      else void act(api.updateMemory(m.id, text));
                    }}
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
                      {m.pinned ? <PinOnIcon sx={{ fontSize: icon.md }} /> : <PinIcon sx={{ fontSize: icon.md }} />}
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
                      <DeleteIcon sx={{ fontSize: icon.md }} />
                    </IconButton>
                  </Tooltip>
                </Box>
                <Typography sx={{ fontSize: typeScale.caption, color: cssVar.label2, mt: 0.5 }}>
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
                    sx={{ mt: 1, minWidth: 220, maxWidth: "100%" }}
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
            </ListRow>
          ))}
        </Box>
      )}
    </Page>
  );
}

function InputMemory({ memory, onSave }: { memory: Memory; onSave: (text: string) => void }) {
  return (
    <InputBase
      defaultValue={memory.text}
      multiline
      onBlur={(e) => {
        const text = e.target.value.trim();
        if (text && text !== memory.text) onSave(text);
      }}
      inputProps={{ "aria-label": `Memory: ${memory.text}` }}
      sx={{
        flex: 1,
        minWidth: 0,
        fontSize: typeScale.body,
        "&:focus-within": { outline: `3px solid ${cssVar.accentRing}`, borderRadius: `${radius.xs}px` },
      }}
    />
  );
}
