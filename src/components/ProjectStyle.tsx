import { Box, FormControlLabel, MenuItem, Switch, TextField, ToggleButton, ToggleButtonGroup, Typography } from "@mui/material";
import { DEFAULT_STYLE, type ModelEntry, type ProjectStyle } from "../api";
import { CARD_SX, CARD_TITLE_SX } from "../ui/surfaces";
import { CloudTag, moreItem, pickOr, useMoreModels } from "./MoreModels";

interface Props {
  style: ProjectStyle | undefined;
  coordinatorModel: string | null | undefined;
  models: ModelEntry[];
  onChange: (style: ProjectStyle, coordinatorModel: string | null) => void;
}

type Choice<K extends keyof ProjectStyle> = { value: ProjectStyle[K]; label: string };

const CHECK_IN: Choice<"checkIn">[] = [
  { value: "rarely", label: "Rarely" },
  { value: "matters", label: "When it matters" },
  { value: "often", label: "Often" },
];
const NEW_THREADS: Choice<"newThreads">[] = [
  { value: "ask", label: "Only when I ask" },
  { value: "helps", label: "When it helps" },
  { value: "freely", label: "Freely" },
];
const UPDATES: Choice<"updates">[] = [
  { value: "brief", label: "Brief" },
  { value: "normal", label: "Normal" },
  { value: "detailed", label: "Detailed" },
];

const CHECK_IN_HINT: Record<ProjectStyle["checkIn"], string> = {
  rarely: "Threads on their own branch edit files without asking. Nothing reaches your folder until you merge.",
  matters: "Threads ask the way your tool settings say.",
  often: "New threads show a plan for you to approve before they change anything.",
};
const NEW_THREADS_HINT: Record<ProjectStyle["newThreads"], string> = {
  ask: "The project chat suggests threads; you press Start.",
  helps: "The project chat queues threads when you ask for work. It never stops one.",
  freely: "The project chat may queue and stop threads on its own.",
};

function Dial<K extends "checkIn" | "newThreads" | "updates">({
  label,
  value,
  choices,
  hint,
  onChange,
}: {
  label: string;
  value: ProjectStyle[K];
  choices: Choice<K>[];
  hint?: string;
  onChange: (v: ProjectStyle[K]) => void;
}) {
  return (
    <Box sx={{ mt: 1.25 }}>
      <Typography id={`dial-${label}`} sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>
        {label}
      </Typography>
      <ToggleButtonGroup
        exclusive
        fullWidth
        size="small"
        value={value}
        aria-labelledby={`dial-${label}`}
        onChange={(_, v: ProjectStyle[K] | null) => v && onChange(v)}
        sx={{ "& .MuiToggleButton-root": { textTransform: "none", fontSize: 13, py: 0.4, lineHeight: 1.3 } }}
      >
        {choices.map((c) => (
          <ToggleButton key={c.value} value={c.value}>
            {c.label}
          </ToggleButton>
        ))}
      </ToggleButtonGroup>
      {hint && <Typography sx={{ mt: 0.5, fontSize: 12.5, color: "var(--oh-label-3)", lineHeight: 1.4 }}>{hint}</Typography>}
    </Box>
  );
}

/** Working style: the project chat switch and the dials that shape how threads run. */
export function ProjectStyleCard({ style, coordinatorModel, models, onChange }: Props) {
  const more = useMoreModels();
  const s = { ...DEFAULT_STYLE, ...style };
  const set = (patch: Partial<ProjectStyle>) => onChange({ ...s, ...patch }, coordinatorModel ?? null);
  return (
    <Box component="section" aria-label="Working style" sx={CARD_SX}>
      <Typography component="h2" sx={CARD_TITLE_SX}>
        Working style
      </Typography>
      <FormControlLabel
        sx={{ mt: 0.5, ml: 0, width: "100%", justifyContent: "space-between", "& .MuiFormControlLabel-label": { fontSize: 15 } }}
        labelPlacement="start"
        label="Project chat"
        control={<Switch size="small" checked={s.coordinator} onChange={(e) => set({ coordinator: e.target.checked })} />}
      />
      <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)", lineHeight: 1.4 }}>
        {s.coordinator
          ? "Talk to the project as a whole. It reads the brief and each thread's report, never whole chats, so a small model can run it."
          : "Turn on to talk to the project as a whole and let it hand work to threads."}
      </Typography>
      <Dial<"checkIn"> label="Check in with me" value={s.checkIn} choices={CHECK_IN} hint={CHECK_IN_HINT[s.checkIn]} onChange={(v) => set({ checkIn: v })} />
      {s.coordinator && (
        <>
          <Dial<"newThreads"> label="Start new threads" value={s.newThreads} choices={NEW_THREADS} hint={NEW_THREADS_HINT[s.newThreads]} onChange={(v) => set({ newThreads: v })} />
          <Dial<"updates"> label="Updates" value={s.updates} choices={UPDATES} hint={s.updates === "brief" ? "Short replies; posts only when a thread needs review or fails." : s.updates === "detailed" ? "Longer replies; posts every time a thread starts or stops." : "Posts when a thread finishes, needs review or fails."} onChange={(v) => set({ updates: v })} />
          <TextField
            select
            size="small"
            fullWidth
            label="Project chat model"
            value={coordinatorModel ?? ""}
            onChange={pickOr(more, (key) => onChange(s, key || null))}
            sx={{ mt: 1.75 }}
            slotProps={{ select: { displayEmpty: true }, inputLabel: { shrink: true } }}
          >
            <MenuItem value="">Same as the project</MenuItem>
            {coordinatorModel && !models.some((m) => m.key === coordinatorModel) && <MenuItem value={coordinatorModel}>{coordinatorModel} (not installed)</MenuItem>}
            {models.map((m) => (
              <MenuItem key={m.key} value={m.key}>
                {m.name}
                <CloudTag model={m} />
              </MenuItem>
            ))}
            {moreItem(more)}
          </TextField>
          <Typography sx={{ mt: 0.5, fontSize: 12.5, color: "var(--oh-label-3)", lineHeight: 1.4 }}>
            A small, fast model is enough: it routes work, it doesn't write code.
          </Typography>
        </>
      )}
    </Box>
  );
}
