import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Box, Button, ButtonBase, Checkbox, Collapse, Dialog, FormControlLabel, MenuItem, Stack, Switch, TextField, Typography } from "@mui/material";
import AddIcon from "@mui/icons-material/AddRounded";
import ChevronIcon from "@mui/icons-material/ExpandMoreRounded";
import { AssistantBird, LOOKS } from "../art/AssistantBird";
import { api, modelName, modelOptionLabel, type AssistantPlan, type AssistantShelf, type ModelEntry, type ModelTests, type Profile, type QuickMessage, type ToolSetting } from "../api";
import { ABILITIES, KEEP_TOOL, TONES, allows, blankAssistant, isAble, setAble, setGroup, toolGroups, usedOf, type Ability, type ToolGroup } from "../ui/assistants";
import { AssistantLibrary } from "./AssistantLibrary";
import { AssistantSchedule } from "./AssistantSchedule";
import { TabBar, TabPanel } from "./frame";
import { ModelChoice } from "./ModelChoice";
import { TryAssistant } from "./TryAssistant";
import { CloudTag, moreItem, pickOr, useMoreModels } from "./MoreModels";

export type Tab = "about" | "library" | "schedule";

interface Props {
  open: boolean;
  models: ModelEntry[];
  /** The model in use, which answers for an assistant without its own. */
  currentModel: string;
  /** The assistant to open on: its id, or "new" for a blank one. The first when left out. */
  start?: string | null;
  /** Opens on the assistant's own files instead of its settings. */
  startTab?: Tab;
  /** `made` is an assistant that was just made. */
  onClose: (changed: boolean, made?: Profile) => void;
  /** Opens Models, once the sheet is out of the way. */
  onFindModel?: () => void;
  /** Opens the Connect apps page, once the sheet is out of the way. */
  onConnect?: () => void;
  /** Opens a chat, once the sheet is out of the way. */
  onOpenChat?: (id: string) => void;
  /** For previews: what to show instead of asking the app. */
  fixture?: { profiles: Profile[]; tools: ToolSetting[]; tried: QuickMessage[]; tests?: ModelTests; library?: AssistantShelf & { open?: string; text?: string }; macApps?: string[]; plan?: AssistantPlan & { open?: string } };
}

/** Icons offered for an assistant that isn't a bird. */
export const ASSISTANT_ICONS = ["🤖", "🧑‍💻", "🔍", "✍️", "🧪", "📚", "🛠️", "🎨", "📊", "🧭", "🌱", "⚡️"];

const focusRing = { fontFamily: "inherit", "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } };
const quiet = { fontSize: 13, lineHeight: 1.4, color: "var(--oh-label-2)" };

const pickSx = (on: boolean, size: number) => ({
  width: size,
  height: size,
  p: 0,
  display: "grid",
  placeItems: "center",
  fontSize: 19,
  border: 0,
  borderRadius: "10px",
  cursor: "pointer",
  bgcolor: on ? "var(--oh-accent-soft)" : "transparent",
  boxShadow: on ? "inset 0 0 0 1.5px var(--oh-accent)" : "none",
  "&:hover": { bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
  ...focusRing,
});

function Question({ children }: { children: ReactNode }) {
  return (
    <Typography component="h3" sx={{ fontSize: 13, fontWeight: 600, lineHeight: 1.4, color: "var(--oh-label-2)", mb: 0.75 }}>
      {children}
    </Typography>
  );
}

/** What each switch means for this assistant. */
function abilityNote(a: Ability, p: Profile): string {
  switch (a.id) {
    case "read":
      return "In the chat's folder and project";
    case "change":
      return p.reviewEdits ? "Shows you each edit before it's made" : "Edits are made without a review";
    case "online":
      return "Web search and pages";
    case "commands":
      return "Commands can also change files";
  }
}

/** One app or plugin: all of it, or the tools you pick. */
function GroupRow({ group, who, disabled, onChoose }: { group: ToolGroup; who: Profile; disabled: boolean; onChoose: (tools: string[]) => void }) {
  const [open, setOpen] = useState(false);
  const used = usedOf(who, group);
  const all = group.tools.length;
  return (
    <Box sx={{ borderTop: "0.5px solid var(--oh-separator)", py: 0.875 }}>
      <Box sx={{ display: "flex", alignItems: "center" }}>
        <ButtonBase
          aria-expanded={open}
          aria-label={`Tools of ${group.name}`}
          onClick={() => setOpen(!open)}
          sx={{ flex: 1, minWidth: 0, justifyContent: "flex-start", textAlign: "left", gap: 0.5, borderRadius: "6px", ...focusRing }}
        >
          <Box sx={{ minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: 15, lineHeight: 1.35 }}>{group.name}</Typography>
            <Typography sx={quiet}>{used === 0 ? "Off" : used === all ? "Everything it offers" : `${used} of ${all} tools`}</Typography>
          </Box>
          <ChevronIcon sx={{ fontSize: 20, color: "var(--oh-label-2)", transform: open ? "rotate(180deg)" : "none", transition: "transform 120ms" }} />
        </ButtonBase>
        <Switch checked={used > 0} disabled={disabled} slotProps={{ input: { "aria-label": group.name } }} onChange={(e) => onChoose(e.target.checked ? group.tools.map((t) => t.name) : [])} />
      </Box>
      <Collapse in={open} unmountOnExit>
        <Box role="group" aria-label={`${group.name} tools`} sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", columnGap: 2, pt: 0.5 }}>
          {group.tools.map((t) => {
            const on = used > 0 && allows(who, t.name);
            const now = used > 0 ? group.tools.filter((x) => allows(who, x.name)).map((x) => x.name) : [];
            return (
              <FormControlLabel
                key={t.name}
                title={t.about}
                control={<Checkbox size="small" disabled={disabled} checked={on} onChange={(e) => onChoose(e.target.checked ? [...now, t.name] : now.filter((x) => x !== t.name))} />}
                label={<Typography sx={{ fontSize: 14 }}>{t.label}</Typography>}
              />
            );
          })}
        </Box>
      </Collapse>
    </Box>
  );
}

/** Make an assistant, or change one: name, job, voice and limits, with a place to try it. */
export function AssistantSheet({ open, models, currentModel, start, startTab, onClose, onFindModel, onConnect, onOpenChat, fixture }: Props) {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  const [tools, setTools] = useState<ToolSetting[]>([]);
  const [macApps, setMacApps] = useState<string[]>([]);
  const [saved, setSaved] = useState<Profile | null>(null);
  const [draft, setDraft] = useState<Profile | null>(null);
  const [changed, setChanged] = useState(false);
  const [more, setMore] = useState(false);
  const cloud = useMoreModels();
  const [emoji, setEmoji] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** Where you were going when unsaved changes stopped you: another assistant, "new", out, or on to Models. */
  const [leaving, setLeaving] = useState<string | null>(null);

  const [tab, setTab] = useState<Tab>("about");
  /** How many files the assistant shown has; null until known. */
  const [files, setFiles] = useState<number | null>(null);
  /** One made here and kept open, to hand over on the way out. */
  const [made, setMade] = useState<Profile | undefined>();

  const show = (p: Profile) => {
    setSaved(p);
    setDraft(p);
    setEmoji(!p.look);
    setDeleting(false);
    setLeaving(null);
    setError(null);
  };

  useEffect(() => {
    if (!open) return;
    let live = true;
    setChanged(false);
    setMade(undefined);
    setTab(startTab ?? "about");
    setMore(false);
    setBusy(false);
    setDraft(null);
    (fixture ? Promise.resolve(fixture.profiles) : api.listProfiles())
      .then((ps) => {
        if (!live) return;
        setProfiles(ps);
        show(start === "new" ? blankAssistant() : (ps.find((p) => p.id === start) ?? ps[0] ?? blankAssistant()));
      })
      .catch((e) => {
        if (!live) return;
        show(blankAssistant());
        setError(String(e));
      });
    (fixture ? Promise.resolve(fixture.tools) : api.listToolSettings())
      .then((t) => live && setTools(t))
      .catch(() => {});
    (fixture ? Promise.resolve(fixture.macApps ?? []) : api.getConnectedApps().then((c) => c.apps.filter((a) => a.on).map((a) => (a.app === "calendar" ? "Calendar" : a.app === "reminders" ? "Reminders" : "Contacts"))))
      .then((a) => live && setMacApps(a))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [open, start, startTab, fixture]);

  const shownId = open ? saved?.id : undefined;
  useEffect(() => {
    setFiles(fixture?.library && shownId ? fixture.library.items.length : null);
    if (fixture || !shownId) return;
    let live = true;
    api
      .assistantLibrary(shownId, null)
      .then((s) => live && setFiles(s.items.length))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [shownId, fixture]);

  const builtIn = useMemo(() => tools.filter((t) => t.source === "Built-in").map((t) => t.name), [tools]);
  const groups = useMemo(() => toolGroups(tools, macApps), [tools, macApps]);
  /** Every tool there is, for an assistant that may use them all and loses some. */
  const known = useMemo(() => [...builtIn, ...groups.flatMap((g) => g.pattern ?? [])], [builtIn, groups]);

  const dirty = !!draft && JSON.stringify(draft) !== JSON.stringify(saved);
  const set = (part: Partial<Profile>) => {
    setLeaving(null);
    setDraft((d) => d && { ...d, ...part });
  };
  const name = draft?.name.trim() || "your assistant";

  /** Where a way out leads, when it isn't just out. */
  const onward = (to: string | null) => {
    if (to === "hub") onFindModel?.();
    else if (to === "connect") onConnect?.();
    else if (to?.startsWith("chat:")) onOpenChat?.(to.slice(5));
  };
  const isOut = (to: string) => to === "out" || to === "hub" || to === "connect" || to.startsWith("chat:");
  const go = (to: string) => {
    if (isOut(to)) {
      onClose(changed, made);
      onward(to);
    } else show(profiles.find((p) => p.id === to) ?? blankAssistant());
  };
  const leave = (to: string) => (dirty ? setLeaving(to) : go(to));

  const save = async () => {
    if (!draft || busy) return;
    setBusy(true);
    try {
      const done = await api.saveProfile(draft);
      if (leaving && !isOut(leaving)) {
        const list = await api.listProfiles();
        setProfiles(list);
        setChanged(true);
        show(list.find((p) => p.id === leaving) ?? blankAssistant());
      } else {
        onClose(true, draft.id ? made : done);
        onward(leaving);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  /** Saves a new assistant and stays, so it can be given files. */
  const saveAndStay = async () => {
    if (!draft || busy) return;
    setBusy(true);
    try {
      const done = await api.saveProfile(draft);
      setProfiles(await api.listProfiles());
      setChanged(true);
      setMade(done);
      show(done);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const remove = async () => {
    if (!draft?.id || busy) return;
    setBusy(true);
    try {
      await api.deleteProfile(draft.id);
      if (made?.id === draft.id) setMade(undefined);
      const list = await api.listProfiles();
      setProfiles(list);
      setChanged(true);
      show(list[0] ?? blankAssistant());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  const toggleTool = (tool: string, on: boolean) => {
    const now = draft?.allowedTools ?? [];
    set({ allowedTools: on ? [...now, tool] : now.filter((t) => t !== tool) });
  };

  const usable = (key: string | null) => (key && models.some((m) => m.key === key) ? key : null);
  const modelSelect = (label: string, field: "fastModel" | "heavyModel", none: string, help: string) => (
    <TextField
      select
      size="small"
      label={label}
      slotProps={{ inputLabel: { shrink: true }, select: { displayEmpty: true } }}
      value={draft?.[field] ?? ""}
      onChange={pickOr(cloud, (key) => set({ [field]: key || null }))}
      helperText={help}
    >
      <MenuItem value="">{none}</MenuItem>
      {models.map((m) => (
        <MenuItem key={m.key} value={m.key}>
          {modelOptionLabel(m)}
          <CloudTag model={m} />
        </MenuItem>
      ))}
      {draft?.[field] && !usable(draft[field]) && <MenuItem value={draft[field]}>{modelName(draft[field])} (not available now)</MenuItem>}
      {moreItem(cloud)}
    </TextField>
  );

  // Tones someone else gave it stay on offer beside ours.
  const tones = [...TONES, ...(saved?.tone ?? []).filter((t) => !TONES.includes(t))];

  return (
    <Dialog
      open={open}
      onClose={() => leave("out")}
      aria-label={draft?.id ? `Edit ${name}` : "New assistant"}
      slotProps={{ paper: { sx: { width: 1000, maxWidth: "calc(100vw - 40px)", height: 740, maxHeight: "calc(100vh - 40px)", m: 0, flexDirection: "row", overflow: "hidden" } } }}
    >
      {draft && (
        <>
          <Box sx={{ flex: 3, minWidth: 0, display: "flex", flexDirection: "column" }}>
            {profiles.length > 0 && (
              <Box
                component="nav"
                aria-label="Assistants"
                sx={{ display: "flex", gap: 0.5, px: 2.25, py: 1, overflowX: "auto", flexShrink: 0, borderBottom: "0.5px solid var(--oh-separator)" }}
              >
                {profiles.map((p) => {
                  const on = p.id === draft.id;
                  return (
                    <ButtonBase
                      key={p.id}
                      aria-current={on || undefined}
                      onClick={() => !on && leave(p.id)}
                      sx={{ flexShrink: 0, gap: 0.75, pl: 0.75, pr: 1.25, height: 36, borderRadius: "10px", fontSize: 14, fontWeight: on ? 600 : 400, bgcolor: on ? "var(--oh-accent-soft)" : "transparent", "&:hover": { bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)" }, ...focusRing }}
                    >
                      <AssistantBird who={on ? { ...draft, name: draft.name || p.name } : p} size={26} />
                      {(on && draft.name.trim()) || p.name}
                    </ButtonBase>
                  );
                })}
                <ButtonBase
                  aria-current={!draft.id || undefined}
                  onClick={() => draft.id && leave("new")}
                  sx={{ flexShrink: 0, gap: 0.5, pl: 0.75, pr: 1.25, height: 36, borderRadius: "10px", fontSize: 14, color: draft.id ? "var(--oh-label-2)" : "var(--oh-label)", fontWeight: draft.id ? 400 : 600, bgcolor: draft.id ? "transparent" : "var(--oh-accent-soft)", "&:hover": { bgcolor: draft.id ? "var(--oh-fill)" : "var(--oh-accent-soft)" }, ...focusRing }}
                >
                  <AddIcon sx={{ fontSize: 19 }} />
                  New
                </ButtonBase>
              </Box>
            )}
            <Box sx={{ px: 3, pt: 1.75, flexShrink: 0 }}>
              <TabBar
                label={`${name}'s settings and files`}
                panelId="assistant-panel"
                value={tab}
                onChange={setTab}
                options={[
                  { id: "about", label: "About" },
                  { id: "library", label: files ? `Library · ${files}` : "Library" },
                  { id: "schedule", label: "Schedule" },
                ]}
              />
            </Box>
            {tab === "schedule" ? (
              <TabPanel id="assistant-panel" labelledBy="assistant-panel-tab-schedule">
                <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto", px: 3, py: 2.5 }}>
                  {saved?.id ? (
                    <AssistantSchedule
                      key={saved.id}
                      who={saved}
                      model={usable(saved.model) ?? currentModel}
                      onConnect={onConnect && (() => leave("connect"))}
                      onOpenChat={onOpenChat && ((id) => leave(`chat:${id}`))}
                      fixture={fixture?.plan}
                    />
                  ) : (
                    <Box sx={{ py: 6, textAlign: "center" }}>
                      <AssistantBird who={draft} size={72} />
                      <Typography sx={{ mt: 1.5, mb: 2, fontSize: 15, lineHeight: 1.45, color: "var(--oh-label-2)" }}>
                        {draft.name.trim() ? `Save ${name} first, then give it a schedule.` : "Give your assistant a name first, then a schedule."}
                      </Typography>
                      {draft.name.trim() ? (
                        <Button variant="contained" disableElevation disabled={busy} onClick={() => void saveAndStay()}>
                          Save and add a schedule
                        </Button>
                      ) : (
                        <Button onClick={() => setTab("about")}>Name it</Button>
                      )}
                    </Box>
                  )}
                </Box>
              </TabPanel>
            ) : tab === "library" ? (
              <TabPanel id="assistant-panel" labelledBy="assistant-panel-tab-library">
                <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto", px: 3, py: 2.5 }}>
                  {draft.id ? (
                    <AssistantLibrary
                      key={draft.id}
                      id={draft.id}
                      name={name}
                      model={usable(draft.model) ?? currentModel}
                      mayKeep={draft.useTools && allows(draft, KEEP_TOOL)}
                      onMayKeep={(on) => {
                        // Everything is allowed until something is taken away.
                        const now = draft.useTools ? (draft.allowedTools ?? known) : [];
                        if (on && draft.useTools && draft.allowedTools === null) return;
                        set({ useTools: draft.useTools || on, allowedTools: on ? [...new Set([...now, KEEP_TOOL])] : now.filter((t) => t !== KEEP_TOOL) });
                      }}
                      onCount={setFiles}
                      fixture={fixture?.library}
                    />
                  ) : (
                    <Box sx={{ py: 6, textAlign: "center" }}>
                      <AssistantBird who={draft} size={72} />
                      <Typography sx={{ mt: 1.5, mb: 2, fontSize: 15, lineHeight: 1.45, color: "var(--oh-label-2)" }}>
                        {draft.name.trim() ? `Save ${name} first, then give it files to work from.` : "Give your assistant a name first, then files to work from."}
                      </Typography>
                      {draft.name.trim() ? (
                        <Button variant="contained" disableElevation disabled={busy} onClick={() => void saveAndStay()}>
                          Save and add files
                        </Button>
                      ) : (
                        <Button onClick={() => setTab("about")}>Name it</Button>
                      )}
                    </Box>
                  )}
                </Box>
              </TabPanel>
            ) : (
            <Stack role="tabpanel" id="assistant-panel" aria-labelledby="assistant-panel-tab-about" key={saved?.id} spacing={2.5} sx={{ flex: 1, minHeight: 0, overflowY: "auto", px: 3, py: 2.5, "& > *": { flexShrink: 0 } }}>
              <Box>
                <Box sx={{ display: "flex", gap: 2, alignItems: "center" }}>
                  <AssistantBird who={draft} size={72} />
                  <TextField
                    label="Name"
                    placeholder="Finch"
                    autoFocus={!draft.id}
                    value={draft.name}
                    onChange={(e) => set({ name: e.target.value })}
                    sx={{ flex: 1, "& input": { fontFamily: "var(--oh-font-display)", fontSize: 21 } }}
                  />
                </Box>
                <Box role="radiogroup" aria-label="Picture" sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.5, mt: 1.25 }}>
                  {Object.entries(LOOKS).map(([look, { label }]) => (
                    <Box key={look} component="button" type="button" role="radio" aria-checked={draft.look === look} aria-label={label} onClick={() => set({ look })} sx={pickSx(draft.look === look, 46)}>
                      <AssistantBird who={{ name: draft.name || "A", look }} size={38} />
                    </Box>
                  ))}
                  {!emoji && (
                    <Button size="small" onClick={() => setEmoji(true)} sx={{ ml: 0.5 }}>
                      or use an emoji
                    </Button>
                  )}
                  {emoji &&
                    ASSISTANT_ICONS.map((icon) => {
                      const on = !draft.look && (draft.icon || "🤖") === icon;
                      return (
                        <Box key={icon} component="button" type="button" role="radio" aria-checked={on} aria-label={`Icon ${icon}`} onClick={() => set({ icon, look: null })} sx={pickSx(on, 34)}>
                          {icon}
                        </Box>
                      );
                    })}
                </Box>
              </Box>

              <TextField
                label={`What should ${name} help with?`}
                placeholder="Edit what I write. Cut what isn't needed and keep it sounding like me."
                multiline
                minRows={2}
                maxRows={8}
                value={draft.systemPrompt}
                onChange={(e) => set({ systemPrompt: e.target.value })}
              />

              <Box>
                <Question>How should {name} sound?</Question>
                <Box role="group" aria-label="Voice" sx={{ display: "flex", flexWrap: "wrap", gap: 0.625, mb: 1.25 }}>
                  {tones.map((t) => {
                    const on = !!draft.tone?.includes(t);
                    return (
                      <ButtonBase
                        key={t}
                        aria-pressed={on}
                        onClick={() => set({ tone: on ? draft.tone?.filter((x) => x !== t) : [...(draft.tone ?? []), t] })}
                        sx={{ px: 1.25, height: 32, borderRadius: "9px", fontSize: 14, bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)", boxShadow: on ? "inset 0 0 0 1.5px var(--oh-accent)" : "none", "&:hover": { bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill-2)" }, ...focusRing }}
                      >
                        {t[0].toUpperCase() + t.slice(1)}
                      </ButtonBase>
                    );
                  })}
                </Box>
                <TextField
                  fullWidth
                  label={`Something ${name} would say`}
                  placeholder="The second paragraph says it better. I'd start there."
                  multiline
                  maxRows={4}
                  value={draft.sample ?? ""}
                  onChange={(e) => set({ sample: e.target.value || null })}
                />
              </Box>

              <Box>
                <Question>What may {name} do?</Question>
                {ABILITIES.map((a) => {
                  const on = isAble(draft, a);
                  return (
                    <Box key={a.id} component="label" sx={{ display: "flex", alignItems: "center", py: 0.875, borderTop: "0.5px solid var(--oh-separator)", cursor: "pointer" }}>
                      <Box sx={{ flex: 1 }}>
                        <Typography sx={{ fontSize: 15, lineHeight: 1.35 }}>{a.label}</Typography>
                        <Typography sx={quiet}>{abilityNote(a, a.id === "change" && !on ? { ...draft, reviewEdits: true } : draft)}</Typography>
                      </Box>
                      <Switch
                        checked={on}
                        // Taking one away from "every tool" needs the list of tools.
                        disabled={draft.allowedTools === null && tools.length === 0}
                        slotProps={{ input: { "aria-label": a.label } }}
                        onChange={(e) => {
                          const next = setAble(draft, a, e.target.checked, known);
                          set(next);
                        }}
                      />
                    </Box>
                  );
                })}
              </Box>

              {groups.length > 0 && (
                <Box>
                  <Question>Which apps and plugins may {name} use?</Question>
                  {groups.map((g) => (
                    <GroupRow key={g.name} group={g} who={draft} disabled={draft.allowedTools === null && tools.length === 0} onChoose={(chosen) => set(setGroup(draft, g, chosen, known))} />
                  ))}
                </Box>
              )}

              <Box>
                <Question>Which model should {name} use?</Question>
                <ModelChoice who={draft} models={models} onPick={(model) => set({ model })} onKit={(kit) => set({ kit })} onFindModel={onFindModel && (() => leave("hub"))} fixture={fixture?.tests} />
              </Box>

              <Box>
                <ButtonBase aria-expanded={more} onClick={() => setMore(!more)} sx={{ gap: 0.25, fontSize: 14, fontWeight: 600, color: "var(--oh-label-2)", borderRadius: "6px", ...focusRing }}>
                  More settings
                  <ChevronIcon sx={{ fontSize: 20, transform: more ? "rotate(180deg)" : "none", transition: "transform 120ms" }} />
                </ButtonBase>
                <Collapse in={more} unmountOnExit>
                  <Stack spacing={2} sx={{ pt: 2 }}>
                    <TextField
                      label="Line under the name"
                      placeholder="Edits your writing and keeps your voice"
                      value={draft.tagline ?? ""}
                      onChange={(e) => set({ tagline: e.target.value || null })}
                      helperText="Without one, the start of the job is shown."
                    />
                    <TextField
                      label="Greeting on Home"
                      placeholder={`What can ${name} help with?`}
                      value={draft.greeting ?? ""}
                      onChange={(e) => set({ greeting: e.target.value || null })}
                    />
                    {modelSelect("Fast model", "fastModel", "Same as the model above", "Planning and looking around.")}
                    {modelSelect("Heavy model", "heavyModel", "Same as the model above", "Edits, the step after looking around, and retries after a failure.")}
                    <TextField
                      label="Check command"
                      placeholder="npm test"
                      value={draft.verifyCommand ?? ""}
                      onChange={(e) => set({ verifyCommand: e.target.value || null })}
                      helperText="Runs after this assistant changes files. If it fails, the model sees why and tries again."
                    />
                    <TextField
                      type="number"
                      label="Tries after a failed check"
                      value={draft.verifyMaxRetries ?? 2}
                      onChange={(e) => {
                        const n = Number(e.target.value);
                        set({ verifyMaxRetries: Number.isFinite(n) ? Math.max(0, Math.min(10, Math.trunc(n))) : 2 });
                      }}
                      slotProps={{ inputLabel: { shrink: true }, htmlInput: { min: 0, max: 10 } }}
                    />
                    <Box>
                      <FormControlLabel control={<Switch checked={draft.reviewEdits} onChange={(e) => set({ reviewEdits: e.target.checked })} />} label="Show me edits before they're made" />
                      <Typography sx={quiet}>You apply or reject each one. A chat can override this.</Typography>
                    </Box>
                    <Box>
                      <FormControlLabel control={<Switch checked={draft.planFirst} onChange={(e) => set({ planFirst: e.target.checked })} />} label="Plan first" />
                      <Typography sx={quiet}>It may only read until you approve its plan. A chat can override this.</Typography>
                    </Box>
                    <Box>
                      <FormControlLabel control={<Switch checked={draft.useTools} onChange={(e) => set({ useTools: e.target.checked })} />} label="Use tools" />
                      {draft.useTools && (
                        <Box>
                          <FormControlLabel
                            control={<Checkbox checked={draft.allowedTools === null} onChange={(e) => set({ allowedTools: e.target.checked ? null : [] })} />}
                            label="All tools, including MCP servers added later"
                          />
                          {draft.allowedTools !== null && (
                            <Box sx={{ pl: 2, display: "flex", flexWrap: "wrap", columnGap: 2 }}>
                              {builtIn.map((t) => (
                                <FormControlLabel
                                  key={t}
                                  control={<Checkbox size="small" checked={allows(draft, t)} onChange={(e) => toggleTool(t, e.target.checked)} />}
                                  label={<Typography sx={{ fontFamily: "var(--oh-mono)", fontSize: 13 }}>{t}</Typography>}
                                />
                              ))}
                            </Box>
                          )}
                        </Box>
                      )}
                    </Box>
                    {draft.id && (
                      <Box sx={{ display: "flex", alignItems: "center", gap: 1, pt: 1.5, borderTop: "0.5px solid var(--oh-separator)" }}>
                        {deleting ? (
                          <>
                            <Typography sx={{ ...quiet, flex: 1 }}>{`Delete ${saved?.name}${files ? ` and ${files === 1 ? "the file" : `the ${files} files`} in its library` : ""}? Its chats stay.`}</Typography>
                            <Button onClick={() => setDeleting(false)}>Keep</Button>
                            <Button color="error" disabled={busy} onClick={() => void remove()}>
                              Delete
                            </Button>
                          </>
                        ) : (
                          <Button color="error" onClick={() => setDeleting(true)} sx={{ ml: -0.75 }}>
                            Delete {saved?.name}…
                          </Button>
                        )}
                      </Box>
                    )}
                  </Stack>
                </Collapse>
              </Box>
            </Stack>
            )}
          </Box>

          <Box sx={{ flex: 2, minWidth: 0, display: "flex", flexDirection: "column", p: 2.5, bgcolor: "var(--oh-sidebar-fallback)", borderLeft: "0.5px solid var(--oh-separator)" }}>
            <TryAssistant key={draft.id || "new"} who={draft} model={usable(draft.model) ?? currentModel} initial={fixture?.tried} />
            {error && (
              <Typography role="alert" sx={{ mt: 1.5, fontSize: 14, color: "var(--oh-red)" }}>
                {error}
              </Typography>
            )}
            <Box sx={{ mt: 2 }}>
              {leaving && (
                <Typography role="status" sx={{ mb: 1, fontSize: 14, lineHeight: 1.4 }}>
                  {draft.id ? `Save your changes to ${name}?` : `Save ${name} first?`}
                </Typography>
              )}
              <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1 }}>
                {leaving ? <Button onClick={() => go(leaving)}>Don't save</Button> : <Button onClick={() => go("out")}>{dirty || !draft.id ? "Cancel" : "Done"}</Button>}
                <Button variant="contained" disableElevation disabled={busy || !draft.name.trim() || (!dirty && !!draft.id)} onClick={() => void save()} sx={{ minWidth: 0 }}>
                  <Box component="span" sx={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    Save {draft.name.trim()}
                  </Box>
                </Button>
              </Box>
            </Box>
          </Box>
        </>
      )}
    </Dialog>
  );
}
