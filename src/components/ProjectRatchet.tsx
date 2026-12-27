import { useEffect, useMemo, useState } from "react";
import {
  Box,
  Button,
  Checkbox,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  IconButton,
  InputBase,
  MenuItem,
  Radio,
  Switch,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from "@mui/material";
import CloseIcon from "@mui/icons-material/Close";
import { api, type Backlog, type Charter, type CharterMenu, type CharterMetric, type Measurement, type ModelEntry, type ProjectCommand, type Ratchet, type RatchetDigest, type RatchetLogLine, type RatchetNightPlan, type RatchetStatus } from "../api";
import { CARD_SX, CARD_TITLE_SX } from "../ui/surfaces";
import { ProjectBacklog } from "./ProjectBacklog";
import { IDLE, RatchetRun } from "./RatchetRun";
import { ProjectBaseline } from "./ProjectBaseline";
import { CHARTER_MENU, RATCHET_APPROVED, RATCHET_DRAFT, RATCHET_INTERVIEW } from "../ratchet/fixture";
import { worksAlone } from "../ui/place";

interface Props {
  projectId: string;
  /** The model that writes suggestions and the draft; the project's own wins in the app. */
  model: string | null;
  models: ModelEntry[];
  /** A fixed state for the preview and tests; actions then stay local. `null` = not started. */
  fixture?: Ratchet | null;
  /** A fixed backlog for the preview and tests. */
  backlogFixture?: Backlog;
  /** A fixed run status for the preview and tests. */
  runFixture?: RatchetStatus;
  nightFixture?: RatchetNightPlan | null;
  digestFixture?: RatchetDigest | null;
  logFixtures?: Record<string, RatchetLogLine[]>;
  /** A fixed Measure Now result for the preview and tests; `null` = never measured. */
  measurementFixture?: Measurement | null;
  /** Opens the logbook in the Dream Journal. */
  onOpenLogbook?: () => void;
  /** Opens the Ratchet tab of another project. */
  onOpenRatchet?: (projectId: string) => void;
}

const NO_BACKLOG: Backlog = { items: [], counts: {}, report: null };

const DAYS = ["S", "M", "T", "W", "T", "F", "S"];
const DAY_NAMES = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

const clean = (e: unknown) => String(e).replace(/^Error: /, "");
const shortModel = (key: string | null) => (key ? key.replace(/^[^:]+::/, "") : "");

/** Which question to show: the first unanswered one. */
function firstOpen(r: Ratchet): number {
  const i = r.interview.answers.findIndex((a) => !a.trim());
  return i < 0 ? r.interview.answers.length - 1 : i;
}

/**
 * Ratchet: hone the goal into a charter before anything
 * runs. Five questions with suggested answers, a draft the app checks, and
 * an Approve button that only works when nothing blocks it. Any later change
 * needs approving again. See docs/plan-self-improvement.md §5.
 */
export function ProjectRatchet({ projectId, model, models, fixture, backlogFixture, runFixture, nightFixture, digestFixture, logFixtures, measurementFixture, onOpenLogbook, onOpenRatchet }: Props) {
  const local = fixture !== undefined;
  const [menu, setMenu] = useState<CharterMenu>(CHARTER_MENU);
  const [r, setR] = useState<Ratchet | null>(fixture ?? null);
  const [loaded, setLoaded] = useState(local);
  const [busy, setBusy] = useState<null | "begin" | "draft" | "approve" | "save">(null);
  const [error, setError] = useState<string | null>(null);
  const [rough, setRough] = useState("");
  const [step, setStep] = useState(0);
  const [text, setText] = useState("");
  const [editing, setEditing] = useState(false);
  const [interviewing, setInterviewing] = useState(false);

  useEffect(() => {
    if (local) {
      setR(fixture ?? null);
      setLoaded(true);
      return;
    }
    let live = true;
    api.ratchetMenu().then((m) => live && setMenu(m)).catch(() => {});
    api
      .ratchetGet(projectId)
      .then((got) => {
        if (!live) return;
        setR(got);
        setLoaded(true);
      })
      .catch((e: unknown) => live && setError(clean(e)));
    return () => {
      live = false;
    };
  }, [projectId, local, fixture]);

  // Keep the question and its answer field in step with the saved interview.
  useEffect(() => {
    if (r?.state === "interview") {
      const i = firstOpen(r);
      setStep(i);
      setText(r.interview.answers[i] ?? "");
    }
    // Only when the session itself changes, not on each answer.
  }, [r?.projectId, r?.state, r?.interview.rough]);

  const run = async <T,>(kind: NonNullable<typeof busy>, work: () => Promise<T>): Promise<T | undefined> => {
    setBusy(kind);
    setError(null);
    try {
      return await work();
    } catch (e) {
      setError(clean(e));
      return undefined;
    } finally {
      setBusy(null);
    }
  };

  const begin = () =>
    run("begin", async () => {
      const next = local
        ? { ...RATCHET_INTERVIEW, interview: { ...RATCHET_INTERVIEW.interview, rough: rough.trim(), answers: ["", "", "", "", ""] } }
        : await api.ratchetBegin(projectId, rough.trim(), model);
      setR(next);
      setInterviewing(false);
    });

  const saveAnswer = async (i: number, value: string): Promise<Ratchet | null> => {
    if (!r) return null;
    if (local) {
      const answers = [...r.interview.answers];
      answers[i] = value.trim();
      const next: Ratchet = { ...r, state: "interview", interview: { ...r.interview, answers } };
      setR(next);
      return next;
    }
    try {
      const next = await api.ratchetAnswer(projectId, i, value);
      setR(next);
      return next;
    } catch (e) {
      setError(clean(e));
      return null;
    }
  };

  const go = async (to: number) => {
    if (!r) return;
    const saved = await saveAnswer(step, text);
    if (!saved) return;
    setStep(to);
    setText(saved.interview.answers[to] ?? "");
  };

  const draft = () =>
    run("draft", async () => {
      const saved = await saveAnswer(step, text);
      if (!saved) return;
      const next = local ? RATCHET_DRAFT : await api.ratchetDraft(projectId, model);
      setR(next);
    });

  const approve = () =>
    run("approve", async () => {
      const next = local ? RATCHET_APPROVED : await api.ratchetApprove(projectId);
      setR(next);
    });

  const saveCharter = (c: Charter) =>
    run("save", async () => {
      const next = local ? { ...(r as Ratchet), charter: c, state: "draft" as const, version: (r?.version ?? 0) + 1 } : await api.ratchetUpdate(projectId, c);
      setR(next);
      setEditing(false);
    });

  const startOver = async () => {
    if (!local) {
      try {
        await api.ratchetReset(projectId);
      } catch (e) {
        setError(clean(e));
        return;
      }
    }
    setR(null);
    setRough("");
  };

  if (!loaded) return null;

  const errors = r?.flags.filter((f) => f.level === "error") ?? [];
  const approved = r?.state === "approved" && r.approvedVersion === r.version;

  return (
    <>
    <Box component="section" aria-label="Ratchet" sx={CARD_SX}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 0.25 }}>
        <Typography component="h2" sx={{ ...CARD_TITLE_SX, flex: 1 }}>
          Ratchet
        </Typography>
        {r?.charter && r.state !== "interview" && (
          <Chip
            size="small"
            label={approved ? `Approved · v${r.version}` : `Draft · v${r.version}`}
            sx={{
              height: 22,
              fontSize: 12,
              fontWeight: 600,
              bgcolor: approved ? "var(--oh-accent-fill, var(--oh-fill))" : "var(--oh-fill)",
              color: approved ? "var(--oh-accent)" : "var(--oh-label-2)",
            }}
          />
        )}
      </Box>

      {!r && (
        <>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
            A ratchet only turns one way. Let Outrein keep improving this project at night, a small change at a time, keeping only what measures better, with every change waiting for your review. First, hone the goal into a charter. Nothing runs until you approve it.
          </Typography>
          <InputBase
            multiline
            minRows={2}
            maxRows={6}
            value={rough}
            onChange={(e) => setRough(e.target.value)}
            placeholder="In your words: what should it keep getting better at?"
            inputProps={{ "aria-label": "What should it keep improving?" }}
            sx={{ width: "100%", fontSize: 15, lineHeight: 1.5, p: 1, borderRadius: "8px", bgcolor: "var(--oh-fill)", "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 } }}
          />
          <Box sx={{ display: "flex", justifyContent: "flex-end", mt: 1 }}>
            <Button variant="contained" size="small" disabled={!rough.trim() || busy !== null} onClick={() => void begin()} startIcon={busy === "begin" ? <CircularProgress size={14} color="inherit" /> : undefined}>
              {busy === "begin" ? "Thinking of Suggestions…" : "Hone the Goal"}
            </Button>
          </Box>
        </>
      )}

      {r && (r.state === "interview" || interviewing) && (
        <Interview
          r={r}
          menu={menu}
          step={step}
          text={text}
          busy={busy}
          onText={setText}
          onGo={(to) => void go(to)}
          onDraft={() => void draft().then(() => setInterviewing(false))}
          onStartOver={() => void startOver()}
        />
      )}

      {r?.charter && r.state !== "interview" && !interviewing && (
        <>
          <CharterView charter={r.charter} menu={menu} />
          {r.flags.length > 0 && (
            <Box component="ul" aria-label="Notes on the charter" sx={{ listStyle: "none", m: 0, mt: 1.5, p: 0, display: "flex", flexDirection: "column", gap: 0.5 }}>
              {r.flags.map((f, i) => (
                <Box
                  component="li"
                  key={i}
                  sx={{
                    fontSize: 13,
                    lineHeight: 1.45,
                    px: 1,
                    py: 0.75,
                    borderRadius: "8px",
                    bgcolor: f.level === "error" ? "color-mix(in srgb, var(--oh-red, #c0392b) 12%, transparent)" : "color-mix(in srgb, var(--oh-orange, #d68910) 12%, transparent)",
                  }}
                >
                  <b>{f.level === "error" ? "Fix first: " : "Worth a look: "}</b>
                  {f.text}
                </Box>
              ))}
            </Box>
          )}
          {r.draftedBy === "answers" && r.state === "draft" && (
            <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)", mt: 1 }}>
              Written from your answers alone, because the model's draft couldn't be used. Check it closely.
            </Typography>
          )}
          <Box sx={{ display: "flex", gap: 1, mt: 1.5, alignItems: "center", flexWrap: "wrap" }}>
            <Button size="small" onClick={() => setEditing(true)}>
              Edit…
            </Button>
            <Button
              size="small"
              onClick={() => {
                const i = 0;
                setStep(i);
                setText(r.interview.answers[i] ?? "");
                setInterviewing(true);
              }}
            >
              Answer Again
            </Button>
            <Box sx={{ flex: 1 }} />
            {approved ? (
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{isProject(r.charter) ? "Approved. Measure Now to see where it stands." : "Approved. Approve items in the backlog, then run it."}</Typography>
            ) : (
              <Tooltip title={errors.length ? errors[0].text : ""}>
                <span>
                  <Button variant="contained" size="small" disabled={errors.length > 0 || busy !== null} onClick={() => void approve()}>
                    Approve Charter
                  </Button>
                </span>
              </Tooltip>
            )}
          </Box>
        </>
      )}

      {error && (
        <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red, #c0392b)", mt: 1 }}>
          {error}
        </Typography>
      )}

      {editing && r?.charter && (
        <EditCharter
          charter={r.charter}
          menu={menu}
          models={models}
          onFind={local ? undefined : () => api.ratchetDetect(projectId)}
          saving={busy === "save"}
          onClose={() => setEditing(false)}
          onSave={(c) => void saveCharter(c)}
        />
      )}
    </Box>
    {r?.charter && r.state !== "interview" && !interviewing && isProject(r.charter) && (
      <ProjectBaseline projectId={projectId} charter={r.charter} fixture={measurementFixture ?? (local ? null : undefined)} />
    )}
    {r?.charter && r.state !== "interview" && !interviewing && (
      <RatchetRun projectId={projectId} approved={approved} ownProject={isProject(r.charter)} onOpenLogbook={onOpenLogbook} onOpenRatchet={onOpenRatchet} fixture={runFixture ?? (local ? IDLE : undefined)} nightFixture={nightFixture} digestFixture={digestFixture} logFixtures={logFixtures} />
    )}
    {r?.charter && r.state !== "interview" && !interviewing && (
      <ProjectBacklog projectId={projectId} lanes={r.charter.lanes} menu={menu} commands={isProject(r.charter) ? r.charter.commands : undefined} fixture={backlogFixture ?? (local ? NO_BACKLOG : undefined)} />
    )}
    </>
  );
}

function Interview({
  r,
  menu,
  step,
  text,
  busy,
  onText,
  onGo,
  onDraft,
  onStartOver,
}: {
  r: Ratchet;
  menu: CharterMenu;
  step: number;
  text: string;
  busy: string | null;
  onText: (t: string) => void;
  onGo: (to: number) => void;
  onDraft: () => void;
  onStartOver: () => void;
}) {
  const q = menu.questions[step];
  const last = step === menu.questions.length - 1;
  const suggestions = r.interview.suggestions[step] ?? [];
  const otherAnswered = r.interview.answers.filter((a, i) => i !== step && a.trim()).length;
  const canDraft = text.trim() !== "" && otherAnswered === menu.questions.length - 1;
  return (
    <Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
        “{r.interview.rough}”
      </Typography>
      <Box sx={{ display: "flex", gap: 0.5, mb: 1 }} aria-hidden>
        {menu.questions.map((_, i) => (
          <Box key={i} sx={{ flex: 1, height: 4, borderRadius: 2, bgcolor: i === step ? "var(--oh-accent)" : r.interview.answers[i]?.trim() ? "color-mix(in srgb, var(--oh-accent) 45%, transparent)" : "var(--oh-fill)" }} />
        ))}
      </Box>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>
        Question {step + 1} of {menu.questions.length}
      </Typography>
      <Typography component="h3" sx={{ fontSize: 15.5, fontWeight: 600, mt: 0.25 }}>
        {q.text}
      </Typography>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1 }}>{q.hint}</Typography>
      {suggestions.length > 0 && (
        <Box role="list" aria-label="Suggested answers" sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, mb: 1 }}>
          {suggestions.map((s) => (
            <Chip
              role="listitem"
              key={s}
              label={s}
              onClick={() => onText(s)}
              variant={text === s ? "filled" : "outlined"}
              sx={{ height: "auto", py: 0.5, maxWidth: "100%", "& .MuiChip-label": { whiteSpace: "normal", fontSize: 13, lineHeight: 1.35 } }}
            />
          ))}
        </Box>
      )}
      <InputBase
        multiline
        minRows={2}
        maxRows={6}
        value={text}
        onChange={(e) => onText(e.target.value)}
        placeholder="Pick a suggestion or write your own."
        inputProps={{ "aria-label": q.text }}
        sx={{ width: "100%", fontSize: 15, lineHeight: 1.5, p: 1, borderRadius: "8px", bgcolor: "var(--oh-fill)", "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 } }}
      />
      <Box sx={{ display: "flex", gap: 1, mt: 1, alignItems: "center" }}>
        <Button size="small" color="inherit" onClick={onStartOver} sx={{ color: "var(--oh-label-2)" }}>
          Start Over
        </Button>
        <Box sx={{ flex: 1 }} />
        <Button size="small" disabled={step === 0} onClick={() => onGo(step - 1)}>
          Back
        </Button>
        {last ? (
          <Button variant="contained" size="small" disabled={!canDraft || busy !== null} onClick={onDraft} startIcon={busy === "draft" ? <CircularProgress size={14} color="inherit" /> : undefined}>
            {busy === "draft" ? "Drafting…" : "Draft the Charter"}
          </Button>
        ) : (
          <Button variant="contained" size="small" disabled={!text.trim()} onClick={() => onGo(step + 1)}>
            Next
          </Button>
        )}
      </Box>
    </Box>
  );
}

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <Box sx={{ py: 0.75, borderTop: "1px solid var(--oh-separator)", fontSize: 14, lineHeight: 1.45, overflowWrap: "anywhere" }}>
      <Box sx={{ color: "var(--oh-label-2)", fontSize: 13, fontWeight: 600, mb: 0.25 }}>{label}</Box>
      <Box>{children}</Box>
    </Box>
  );
}

const isProject = (c: Charter) => c.target === "project";
const MONO = "var(--oh-mono, ui-monospace)";

function CharterView({ charter: c, menu }: { charter: Charter; menu: CharterMenu }) {
  const command = (id: string) => (id.startsWith("cmd:") ? c.commands.find((x) => x.id === id.slice(4)) : undefined);
  const label = (id: string) => command(id)?.name ?? menu.metrics.find((m) => m.id === id)?.label ?? id;
  const isMetric = (id: string) => !!command(id) || menu.metrics.some((m) => m.id === id);
  const nights = c.budget.nights.map((d) => DAY_NAMES[d]?.slice(0, 3)).join(" ");
  return (
    <Box aria-label="Charter">
      <Typography sx={{ fontSize: 15, lineHeight: 1.5, mb: 1, fontWeight: 500 }}>{c.mission}</Typography>
      {c.audience && <Row label="For">{c.audience}</Row>}
      {isProject(c) && (
        <Row label="Measured by">
          <Box component="ul" sx={{ m: 0, pl: 2 }}>
            {c.commands.map((x) => (
              <li key={x.id}>
                {x.name} <Box component="span" sx={{ fontFamily: MONO, fontSize: 12.5, color: "var(--oh-label-2)" }}>{x.run}</Box>
                {x.pattern && <span style={{ color: "var(--oh-label-2)" }}> · reads a number, {x.better} is better</span>}
                {(x.repeat ?? 1) > 1 && <span style={{ color: "var(--oh-label-2)" }}> · {x.repeat} runs</span>}
                {x.hidden && <Chip size="small" label="held out" sx={{ ml: 0.75, height: 18, fontSize: 11 }} />}
              </li>
            ))}
          </Box>
          {c.setup && (
            <Box sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.25 }}>
              Setup first: <Box component="span" sx={{ fontFamily: MONO, fontSize: 12.5 }}>{c.setup}</Box>
            </Box>
          )}
        </Row>
      )}
      {!isProject(c) && <Row label="Metrics">
        <Box component="ul" sx={{ m: 0, pl: 2 }}>
          {c.metrics.map((m, i) => (
            <li key={i}>
              {label(m.id)}
              {m.model && <span style={{ color: "var(--oh-label-2)" }}> · {shortModel(m.model)}</span>}
              {m.primary && <Chip size="small" label="primary" sx={{ ml: 0.75, height: 18, fontSize: 11 }} />}
              {m.note && <Box sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{m.note}</Box>}
            </li>
          ))}
        </Box>
      </Row>}
      {isProject(c) && (
        <Row label="Must get better">
          {c.metrics.filter((m) => m.primary).map((m) => label(m.id)).join(", ") || "—"}
          {c.metrics.some((m) => m.primary && command(m.id)?.pattern) ? "" : <span style={{ color: "var(--oh-label-2)" }}> · or the item's own check passes</span>}
        </Row>
      )}
      <Row label="Never worse">{c.gates.map((g) => (isMetric(g) ? label(g) : `\`${g}\``)).join(", ")}</Row>
      <Row label="Off limits">
        {c.offLimits.length > 0 && <Box sx={{ fontFamily: "var(--oh-mono, ui-monospace)", fontSize: 12.5 }}>
            {c.offLimits.map((p) => (
              <div key={p}>{p}</div>
            ))}
          </Box>}
        <Box sx={{ fontSize: 12.5, color: "var(--oh-label-3)" }}>
          {isProject(c) ? "Always: your existing tests (it may add new ones), CI." : "Always: the bench, the charter, the loop's own code and guard rails, CI."}
        </Box>
        {c.nonGoals.length > 0 && <Box sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.25 }}>Not the goal: {c.nonGoals.join("; ")}</Box>}
      </Row>
      <Row label="Lanes">
        <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap" }}>
          {c.lanes.map((l) => (
            <Tooltip key={l} title={menu.lanes.find((x) => x.id === l)?.what ?? ""}>
              <Chip size="small" label={l} sx={{ height: 22 }} />
            </Tooltip>
          ))}
        </Box>
      </Row>
      <Row label="Budget">
        {c.budget.hoursPerNight} h a night, {nights || "no nights"}, {c.budget.acOnly ? "plugged in" : "on battery too"}, {c.budget.diskGb} GB. Models: {c.budget.models.map(shortModel).join(", ") || "none yet"}.
      </Row>
      <Row label="Review">
        {c.review.mode === "draftPr" ? "Local branches and draft pull requests" : "Local branches"}. Pauses at {c.review.pauseAfter} waiting. Never merges.
      </Row>
    </Box>
  );
}

const lines = (s: string) => s.split("\n").map((l) => l.trim()).filter(Boolean);

const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "cmd";

function EditCharter({
  charter,
  menu,
  models,
  saving,
  onFind,
  onClose,
  onSave,
}: {
  charter: Charter;
  menu: CharterMenu;
  models: ModelEntry[];
  saving: boolean;
  /** Looks through the project's folder for commands; absent in the preview. */
  onFind?: () => Promise<{ setup: string; commands: ProjectCommand[] }>;
  onClose: () => void;
  onSave: (c: Charter) => void;
}) {
  const [c, setC] = useState<Charter>(charter);
  const project = isProject(charter);
  const [gates, setGates] = useState((project ? charter.gates.filter((g) => !g.startsWith("cmd:")) : charter.gates).join("\n"));
  // Project charters: which commands are gates, and which one is primary.
  const [gated, setGated] = useState<string[]>(charter.gates.filter((g) => g.startsWith("cmd:")).map((g) => g.slice(4)));
  const [primary, setPrimary] = useState<string | null>(charter.metrics.find((m) => m.primary)?.id.replace(/^cmd:/, "") ?? charter.commands[0]?.id ?? null);
  const [finding, setFinding] = useState<string | null>(null);
  const setCommand = (i: number, patch: Partial<ProjectCommand>) => setC((x) => ({ ...x, commands: x.commands.map((k, j) => (j === i ? { ...k, ...patch } : k)) }));
  const addCommands = (found: ProjectCommand[]) =>
    setC((x) => {
      const fresh = found.filter((f) => !x.commands.some((k) => k.run === f.run));
      setGated((g) => [...g, ...fresh.map((f) => f.id).filter((id) => !g.includes(id))]);
      if (!primary && fresh[0]) setPrimary(fresh[0].id);
      return { ...x, commands: [...x.commands, ...fresh] };
    });
  const find = async () => {
    if (!onFind) return;
    setFinding("Looking…");
    try {
      const d = await onFind();
      addCommands(d.commands);
      if (!c.setup && d.setup) setC((x) => ({ ...x, setup: d.setup }));
      setFinding(d.commands.length ? null : "Found no test, type-check or build commands in the folder.");
    } catch (e) {
      setFinding(clean(e));
    }
  };
  const save = () => {
    if (!project) {
      onSave({ ...c, gates: lines(gates), offLimits: lines(off), nonGoals: lines(nonGoals) });
      return;
    }
    // Ids come from names for new rows; the backend makes them unique.
    const commands = c.commands.map((k) => ({ ...k, id: k.id || slug(k.name || k.run) }));
    const ids = commands.map((k) => k.id);
    const top = primary && ids.includes(primary) ? primary : ids[0];
    onSave({
      ...c,
      commands,
      metrics: commands.map((k) => ({ id: `cmd:${k.id}`, model: null, note: "", primary: k.id === top })),
      gates: [...gated.filter((g) => ids.includes(g)).map((g) => `cmd:${g}`), ...lines(gates)],
      offLimits: lines(off),
      nonGoals: lines(nonGoals),
    });
  };
  const [off, setOff] = useState(charter.offLimits.join("\n"));
  const [nonGoals, setNonGoals] = useState(charter.nonGoals.join("\n"));
  const modelKeys = useMemo(() => {
    const keys = worksAlone(models).map((m) => m.key);
    for (const k of [...charter.budget.models, ...charter.metrics.map((m) => m.model ?? "")]) if (k && !keys.includes(k)) keys.push(k);
    return keys;
  }, [models, charter]);
  const setMetric = (i: number, patch: Partial<CharterMetric>) =>
    setC((x) => ({ ...x, metrics: x.metrics.map((m, j) => (j === i ? { ...m, ...patch } : patch.primary ? { ...m, primary: false } : m)) }));
  const kind = (id: string) => menu.metrics.find((m) => m.id === id);

  return (
    <Dialog open onClose={onClose} maxWidth="md" fullWidth aria-labelledby="edit-charter-title">
      <DialogTitle id="edit-charter-title">Edit the Charter</DialogTitle>
      <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 2, pt: "8px !important" }}>
        <TextField label="Mission" multiline minRows={2} value={c.mission} onChange={(e) => setC({ ...c, mission: e.target.value })} />
        <TextField label="Who it's for" value={c.audience} onChange={(e) => setC({ ...c, audience: e.target.value })} />
        {project && (
          <Box>
            <Typography sx={{ fontSize: 13, fontWeight: 600 }}>Commands that measure the project</Typography>
            <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)", mb: 1 }}>
              Each runs in a copy of the project and passes when it exits 0. A pattern reads a number from its output, such as the test count. The primary one must get better; gates must keep passing.
            </Typography>
            {c.commands.map((k, i) => (
              <Box key={i} sx={{ mb: 1.25 }}>
              <Box sx={{ display: "grid", gridTemplateColumns: "auto 1fr 1.6fr 1.2fr 104px auto auto", gap: 1, alignItems: "center" }}>
                <Tooltip title="Primary: a kept change must improve this one">
                  <Radio size="small" checked={primary === k.id} onChange={() => setPrimary(k.id)} disabled={!k.id} slotProps={{ input: { "aria-label": `Make ${k.name || `command ${i + 1}`} primary` } }} />
                </Tooltip>
                <TextField size="small" label="Name" value={k.name} onChange={(e) => setCommand(i, { name: e.target.value })} />
                <TextField size="small" label="Command" value={k.run} onChange={(e) => setCommand(i, { run: e.target.value })} slotProps={{ htmlInput: { style: { fontFamily: MONO, fontSize: 13 } } }} />
                <TextField size="small" label="Reads a number (pattern)" value={k.pattern} onChange={(e) => setCommand(i, { pattern: e.target.value })} slotProps={{ htmlInput: { style: { fontFamily: MONO, fontSize: 13 } } }} />
                <TextField select size="small" label="Better" value={k.better} disabled={!k.pattern} onChange={(e) => setCommand(i, { better: e.target.value as "higher" | "lower" })}>
                  <MenuItem value="higher">Higher</MenuItem>
                  <MenuItem value="lower">Lower</MenuItem>
                </TextField>
                <FormControlLabel
                  sx={{ m: 0 }}
                  control={<Checkbox size="small" checked={gated.includes(k.id)} disabled={!k.id} onChange={(e) => setGated((g) => (e.target.checked ? [...g, k.id] : g.filter((x) => x !== k.id)))} />}
                  label={<span style={{ fontSize: 13 }}>Gate</span>}
                />
                <IconButton size="small" aria-label={`Remove ${k.name || `command ${i + 1}`}`} onClick={() => setC({ ...c, commands: c.commands.filter((_, j) => j !== i) })}>
                  <CloseIcon fontSize="small" />
                </IconButton>
              </Box>
              <Box sx={{ display: "flex", gap: 2, alignItems: "center", pl: 5, mt: 0.5 }}>
                <Tooltip title="For timings and other noisy numbers: the middle reading counts, and a change only counts when the runs don't overlap.">
                  <TextField select size="small" label="Runs" value={k.repeat ?? 1} onChange={(e) => setCommand(i, { repeat: Number(e.target.value) })} sx={{ width: 96 }}>
                    {[1, 3, 5].map((n) => (
                      <MenuItem key={n} value={n}>
                        {n}
                      </MenuItem>
                    ))}
                  </TextField>
                </Tooltip>
                <FormControlLabel
                  sx={{ m: 0 }}
                  control={<Checkbox size="small" checked={!!k.hidden} onChange={(e) => setCommand(i, { hidden: e.target.checked })} />}
                  label={<span style={{ fontSize: 13 }}>Held out: the worker never sees it</span>}
                />
              </Box>
              </Box>
            ))}
            <Box sx={{ display: "flex", gap: 1, alignItems: "center" }}>
              <Button
                size="small"
                onClick={() => {
                  const id = `cmd${c.commands.length + 1}`;
                  setC({ ...c, commands: [...c.commands, { id, name: "", run: "", pattern: "", better: "higher", timeoutMin: 10 }] });
                  setGated((g) => [...g, id]);
                }}
              >
                Add Command
              </Button>
              {onFind && (
                <Button size="small" onClick={() => void find()} disabled={finding === "Looking…"}>
                  Find Commands
                </Button>
              )}
              {finding && <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)" }}>{finding}</Typography>}
            </Box>
            <TextField
              size="small"
              label="Setup"
              helperText="Runs once in a fresh copy before the commands, and again when a lockfile changes."
              value={c.setup}
              onChange={(e) => setC({ ...c, setup: e.target.value })}
              slotProps={{ htmlInput: { style: { fontFamily: MONO, fontSize: 13 } } }}
              sx={{ mt: 1.5, width: "100%" }}
            />
          </Box>
        )}
        {!project && <Box>
          <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 0.5 }}>Metrics</Typography>
          {c.metrics.map((m, i) => (
            <Box key={i} sx={{ display: "grid", gridTemplateColumns: "auto 1.3fr 1fr 1.4fr auto", gap: 1, alignItems: "center", mb: 1 }}>
              <Tooltip title="Primary: a kept change must improve this one">
                <Radio size="small" checked={m.primary} onChange={() => setMetric(i, { primary: true })} slotProps={{ input: { "aria-label": `Make metric ${i + 1} primary` } }} />
              </Tooltip>
              <TextField select size="small" label="Metric" value={m.id} onChange={(e) => setMetric(i, { id: e.target.value })}>
                {menu.metrics.map((k) => (
                  <MenuItem key={k.id} value={k.id}>
                    {k.label}
                  </MenuItem>
                ))}
              </TextField>
              <TextField select size="small" label="Model" value={m.model ?? ""} disabled={kind(m.id)?.perModel === false} onChange={(e) => setMetric(i, { model: e.target.value || null })}>
                <MenuItem value="">—</MenuItem>
                {modelKeys.map((k) => (
                  <MenuItem key={k} value={k}>
                    {shortModel(k)}
                  </MenuItem>
                ))}
              </TextField>
              <TextField size="small" label="Note" value={m.note} onChange={(e) => setMetric(i, { note: e.target.value })} />
              <IconButton size="small" aria-label={`Remove metric ${i + 1}`} onClick={() => setC({ ...c, metrics: c.metrics.filter((_, j) => j !== i) })}>
                <CloseIcon fontSize="small" />
              </IconButton>
            </Box>
          ))}
          <Button size="small" onClick={() => setC({ ...c, metrics: [...c.metrics, { id: "bench_pass_rate", model: c.budget.models[0] ?? null, note: "", primary: c.metrics.length === 0 }] })}>
            Add Metric
          </Button>
        </Box>}
        <TextField
          label={project ? "Other commands that must pass" : "Must never get worse"}
          helperText={project ? "One per line, on top of the gates above." : `One per line: a metric (${menu.metrics.map((m) => m.id).join(", ")}) or a command that must pass.`}
          multiline
          minRows={2}
          value={gates}
          onChange={(e) => setGates(e.target.value)}
        />
        <TextField label="Off limits" helperText={project ? "Path patterns, one per line. Your existing tests and CI config are always off limits too." : `Path patterns, one per line. Always off limits too: ${menu.alwaysOffLimits.join(", ")}`} multiline minRows={2} value={off} onChange={(e) => setOff(e.target.value)} />
        <TextField label="Not the goal" helperText="One per line." multiline minRows={2} value={nonGoals} onChange={(e) => setNonGoals(e.target.value)} />
        <Box>
          <Typography sx={{ fontSize: 13, fontWeight: 600 }}>Lanes</Typography>
          {menu.lanes.filter((l) => l.targets.includes(project ? "project" : "outrein") || c.lanes.includes(l.id)).map((l) => (
            <FormControlLabel
              key={l.id}
              sx={{ display: "flex", alignItems: "flex-start", m: 0, mt: 0.5 }}
              control={
                <Checkbox
                  size="small"
                  sx={{ py: 0.25 }}
                  checked={c.lanes.includes(l.id)}
                  onChange={(e) => setC({ ...c, lanes: e.target.checked ? [...c.lanes, l.id] : c.lanes.filter((x) => x !== l.id) })}
                />
              }
              label={
                <Box sx={{ fontSize: 14 }}>
                  <b>{l.id}</b> <span style={{ color: "var(--oh-label-2)" }}>{l.what}</span>
                </Box>
              }
            />
          ))}
        </Box>
        <Box sx={{ display: "flex", gap: 2, flexWrap: "wrap", alignItems: "center" }}>
          <TextField
            size="small"
            type="number"
            label="Hours a night"
            value={c.budget.hoursPerNight}
            slotProps={{ htmlInput: { min: 0, max: 24, step: 0.5 } }}
            onChange={(e) => setC({ ...c, budget: { ...c.budget, hoursPerNight: Number(e.target.value) } })}
            sx={{ width: 130 }}
          />
          <ToggleButtonGroup
            size="small"
            value={c.budget.nights}
            onChange={(_, v: number[]) => setC({ ...c, budget: { ...c.budget, nights: [...v].sort() } })}
            aria-label="Nights"
          >
            {DAYS.map((d, i) => (
              <ToggleButton key={i} value={i} aria-label={DAY_NAMES[i]} sx={{ width: 34 }}>
                {d}
              </ToggleButton>
            ))}
          </ToggleButtonGroup>
          <FormControlLabel control={<Switch checked={c.budget.acOnly} onChange={(e) => setC({ ...c, budget: { ...c.budget, acOnly: e.target.checked } })} />} label="Plugged in only" />
          <TextField size="small" type="number" label="Disk (GB)" value={c.budget.diskGb} onChange={(e) => setC({ ...c, budget: { ...c.budget, diskGb: Number(e.target.value) } })} sx={{ width: 110 }} />
        </Box>
        <TextField
          select
          size="small"
          label="Models it may use"
          slotProps={{ select: { multiple: true, renderValue: (v: unknown) => (v as string[]).map(shortModel).join(", ") } }}
          value={c.budget.models}
          onChange={(e) => setC({ ...c, budget: { ...c.budget, models: typeof e.target.value === "string" ? e.target.value.split(",") : (e.target.value as string[]) } })}
        >
          {modelKeys.map((k) => (
            <MenuItem key={k} value={k}>
              {shortModel(k)}
            </MenuItem>
          ))}
        </TextField>
        <Box sx={{ display: "flex", gap: 2, alignItems: "center" }}>
          <TextField select size="small" label="Review" value={c.review.mode} onChange={(e) => setC({ ...c, review: { ...c.review, mode: e.target.value as "branch" | "draftPr" } })} sx={{ width: 260 }}>
            <MenuItem value="branch">Local branches</MenuItem>
            <MenuItem value="draftPr">Branches and draft pull requests</MenuItem>
          </TextField>
          <TextField
            size="small"
            type="number"
            label="Pause when this many wait"
            value={c.review.pauseAfter}
            slotProps={{ htmlInput: { min: 1, max: 20 } }}
            onChange={(e) => setC({ ...c, review: { ...c.review, pauseAfter: Number(e.target.value) } })}
            sx={{ width: 200 }}
          />
        </Box>
      </DialogContent>
      <DialogActions>
        <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)", flex: 1, pl: 2 }}>Saving changes the charter, so it needs approving again.</Typography>
        <Button onClick={onClose}>Cancel</Button>
        <Button
          variant="contained"
          disabled={saving}
          onClick={save}
        >
          Save
        </Button>
      </DialogActions>
    </Dialog>
  );
}
