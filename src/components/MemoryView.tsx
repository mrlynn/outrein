import { useEffect, useMemo, useRef, useState, type ComponentProps } from "react";
import { Box, Button, IconButton, InputBase, MenuItem, Tab, Tabs, TextField, Tooltip, Typography, useMediaQuery } from "@mui/material";
import DeleteIcon from "@mui/icons-material/DeleteOutlineRounded";
import PinIcon from "@mui/icons-material/PushPinOutlined";
import PinOnIcon from "@mui/icons-material/PushPinRounded";
import { api, type Memory, type Project } from "../api";
import { EmptyState, ErrorState, ListRow, LoadingState, SearchField, usePageSearch } from "./design";
import { DreamJournal, JournalSwitcher, type JournalTab } from "./DreamJournal";
import { cssVar, icon, layout, radius, typeScale } from "../design/tokens";
import { formatWhen } from "../ui/format";

export type MemoryTab = "memory" | "dreams";

type JournalProps = ComponentProps<typeof DreamJournal>;

export function MemoryView({
  fixture,
  projects: projectsProp,
  highlightId,
  startEditingScope,
  tab: tabProp,
  onTabChange,
  dreamsDot = false,
  journal,
}: {
  fixture?: Memory[];
  projects?: Project[];
  highlightId?: string | null;
  startEditingScope?: string | null;
  /** Which Memory tab is open. Memory by default. */
  tab?: MemoryTab;
  onTabChange?: (tab: MemoryTab) => void;
  /** Something in Dreams needs a look, such as unread nights or Morning review. */
  dreamsDot?: boolean;
  /** Dream Journal props, used when the Dreams tab is open. */
  journal?: JournalProps;
}) {
  const [innerTab, setInnerTab] = useState<MemoryTab>(tabProp ?? "memory");
  const tab = tabProp ?? innerTab;
  const setTab = (next: MemoryTab) => {
    setInnerTab(next);
    onTabChange?.(next);
  };
  useEffect(() => {
    if (tabProp) setInnerTab(tabProp);
  }, [tabProp]);

  const [memories, setMemories] = useState<Memory[]>(fixture ?? []);
  const [projects, setProjects] = useState<Project[]>(projectsProp ?? []);
  const [ready, setReady] = useState(!!fixture);
  const [query, setQuery] = useState("");
  const [scopeEdit, setScopeEdit] = useState<string | null>(startEditingScope ?? null);
  const [error, setError] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const reducedMotion = useMediaQuery("(prefers-reduced-motion: reduce)");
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
  const journalProps: JournalProps = journal ?? { onOpenChat: () => {}, onSleep: () => {} };
  const [journalTab, setJournalTab] = useState<JournalTab>(journalProps.initialTab ?? "nights");
  useEffect(() => {
    if (journalProps.initialTab) setJournalTab(journalProps.initialTab);
  }, [journalProps.initialTab]);

  return (
    <Box sx={{ flex: 1, display: "flex", flexDirection: "column", minHeight: 0 }}>
      <Box sx={{ flexShrink: 0, maxWidth: layout.page, width: "100%", mx: "auto", px: { xs: 3, sm: 5 }, pt: 4.5 }}>
        <Typography
          component="h1"
          sx={{
            fontFamily: "var(--oh-font-display)",
            fontSize: typeScale.large,
            fontWeight: 600,
            letterSpacing: "-0.022em",
            lineHeight: 1.1,
            m: 0,
          }}
        >
          Memory
        </Typography>
        {tab === "memory" && (
          <Typography sx={{ fontSize: typeScale.callout, lineHeight: 1.45, color: "var(--oh-label-2)", maxWidth: layout.reading, mt: 0.75 }}>
            Facts Outrein keeps for later chats. Edit, pin, or scope any of them.
          </Typography>
        )}
        {tab === "dreams" && (
          <Typography sx={{ fontSize: typeScale.callout, lineHeight: 1.45, color: "var(--oh-label-2)", maxWidth: layout.reading, mt: 0.75 }}>
            What Outrein learned while it slept. Nothing changes until you keep it.
          </Typography>
        )}
        <Box
          data-memory-nav=""
          sx={{
            mt: 2,
            display: "flex",
            alignItems: "flex-end",
            justifyContent: "space-between",
            flexWrap: "wrap",
            columnGap: 2,
            rowGap: 1,
            borderBottom: "0.5px solid var(--oh-separator)",
          }}
        >
          <Tabs
            value={tab}
            onChange={(_, next: MemoryTab) => setTab(next)}
            aria-label="Memory sections"
            sx={{
              minHeight: 36,
              "& .MuiTabs-indicator": {
                height: 2,
                bgcolor: "var(--oh-accent)",
                transition: reducedMotion ? "none" : undefined,
              },
              "& .MuiTab-root": {
                minHeight: 36,
                minWidth: 0,
                px: 0,
                mr: 3,
                py: 1.1,
                fontSize: 14.5,
                fontWeight: 500,
                color: "var(--oh-label-2)",
                textTransform: "none",
              },
              "& .Mui-selected": { color: "var(--oh-label)", fontWeight: 600 },
            }}
          >
            <Tab value="memory" label="Memory" id="memory-tab-memory" aria-controls="memory-panel-memory" />
            <Tab
              value="dreams"
              id="memory-tab-dreams"
              aria-controls="memory-panel-dreams"
              aria-label={dreamsDot ? "Dreams, something needs attention" : "Dreams"}
              label={
                <Box component="span" sx={{ display: "inline-flex", alignItems: "center", gap: 0.75 }}>
                  Dreams
                  {dreamsDot && (
                    <Box
                      component="span"
                      aria-hidden
                      sx={{ width: 7, height: 7, borderRadius: "50%", bgcolor: "var(--oh-lamp-mark)", flexShrink: 0, mt: -0.75 }}
                    />
                  )}
                </Box>
              }
            />
          </Tabs>
          {tab === "dreams" && (
            <Box sx={{ ml: "auto", mb: 0.6, display: "flex", alignItems: "center" }}>
              <JournalSwitcher value={journalTab} onChange={setJournalTab} />
            </Box>
          )}
        </Box>
      </Box>
      {tab === "dreams" ? (
        <Box
          role="tabpanel"
          id="memory-panel-dreams"
          aria-labelledby="memory-tab-dreams"
          sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}
        >
          <DreamJournal
            key={`${journalProps.initialNight ?? "latest"}-${journalProps.initialTab ?? "nights"}`}
            {...journalProps}
            tab={journalTab}
            onTabChange={setJournalTab}
            hideSwitcher
          />
        </Box>
      ) : (
        <Box
          role="tabpanel"
          id="memory-panel-memory"
          aria-labelledby="memory-tab-memory"
          sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}
        >
          <Box sx={{ maxWidth: layout.page, mx: "auto", px: { xs: 3, sm: 5 }, pt: 3, pb: 8 }}>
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
          </Box>
        </Box>
      )}
    </Box>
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
