import { useState } from "react";
import { Box, Button, Checkbox, FormControlLabel, Popover, Typography } from "@mui/material";
import FilterIcon from "@mui/icons-material/TuneRounded";
import type { RoostBoard as Board, RoostCard, RoostHand, RoostJob } from "../api";
import { cssVar, typeScale } from "../design/tokens";
import { COLUMNS, JOB_LABEL, KIND_LABEL, NO_FILTERS, RECENCY_LABEL, STATE_LABEL, chips, hasFilters, type CardState, type Column, type Filters, type Recency } from "../ui/roostBoard";
import { RoostToken } from "./RoostToken";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;

function Group<T extends string>({ label, all, value, labelOf, onChange }: { label: string; all: readonly T[]; value: T[]; labelOf: (v: T) => string; onChange: (next: T[]) => void }) {
  if (!all.length) return null;
  return (
    <Box component="fieldset" sx={{ m: 0, p: 0, border: 0, "& + &": { mt: 1.5 } }}>
      <Typography component="legend" sx={{ ...NOTE, fontWeight: 600, color: cssVar.label, p: 0, mb: 0.25 }}>
        {label}
      </Typography>
      <Box sx={{ display: "flex", flexDirection: "column" }}>
        {all.map((v) => {
          const on = value.includes(v);
          return (
            <FormControlLabel
              key={v}
              sx={{ ml: -0.5, mr: 0, "& .MuiFormControlLabel-label": { fontSize: typeScale.small } }}
              control={<Checkbox size="small" checked={on} onChange={() => onChange(on ? value.filter((x) => x !== v) : [...value, v])} />}
              label={labelOf(v)}
            />
          );
        })}
      </Box>
    </Box>
  );
}

/** One Filter button that opens a panel of every way a board can be narrowed. */
export function RoostFilterButton({ board, everyone, names, value, onChange }: { board: Board; everyone: RoostHand[]; names: string[]; value: Filters; onChange: (next: Filters) => void }) {
  const [at, setAt] = useState<HTMLElement | null>(null);
  const set = <K extends keyof Filters>(key: K, next: Filters[K]) => onChange({ ...value, [key]: next });
  return (
    <>
      <Button
        size="small"
        startIcon={<FilterIcon fontSize="small" />}
        aria-haspopup="dialog"
        aria-label={`Filter${hasFilters(value) ? `, ${chips(board, value).length} on` : ""}`}
        onClick={(e) => setAt(e.currentTarget)}
      >
        Filter
      </Button>
      <Popover
        open={!!at}
        anchorEl={at}
        onClose={() => setAt(null)}
        anchorOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{ paper: { role: "dialog", "aria-label": "Filter", sx: { p: 2, mt: 0.5, width: 280, maxHeight: "70vh", overflowY: "auto" } } }}
      >
        <Box sx={{ display: "flex", alignItems: "center", justifyContent: "space-between", mb: 1 }}>
          <Typography sx={{ fontSize: typeScale.body, fontWeight: 600 }}>Filter</Typography>
          {hasFilters(value) && (
            <Button size="small" sx={{ mr: -1 }} onClick={() => onChange(NO_FILTERS)}>
              Clear all
            </Button>
          )}
        </Box>
        <Group label="Projects" all={names} value={value.projects} labelOf={(v) => v} onChange={(next) => set("projects", next)} />
        <Group label="Stage" all={COLUMNS.map((c) => c.id)} value={value.stages} labelOf={(v: Column) => COLUMNS.find((c) => c.id === v)?.name ?? v} onChange={(next) => set("stages", next)} />
        <Box component="fieldset" sx={{ m: 0, mt: 1.5, p: 0, border: 0 }}>
          <Typography component="legend" sx={{ ...NOTE, fontWeight: 600, color: cssVar.label, p: 0, mb: 0.25 }}>
            Assistant
          </Typography>
          <Box sx={{ display: "flex", flexDirection: "column" }}>
            {everyone.map((h) => {
              const on = value.hands.includes(h.key);
              return (
                <FormControlLabel
                  key={h.key}
                  sx={{ ml: -0.5, mr: 0, "& .MuiFormControlLabel-label": { display: "flex", alignItems: "center", gap: 0.75, fontSize: typeScale.small } }}
                  control={<Checkbox size="small" checked={on} onChange={() => set("hands", on ? value.hands.filter((x) => x !== h.key) : [...value.hands, h.key])} />}
                  label={
                    <>
                      <RoostToken who={h.who} app={h.app} size={20} />
                      {h.name}
                    </>
                  }
                />
              );
            })}
          </Box>
        </Box>
        <Group label="Job" all={["build", "test", "review"] as const satisfies readonly RoostJob[]} value={value.jobs} labelOf={(v: RoostJob) => JOB_LABEL[v]} onChange={(next) => set("jobs", next)} />
        <Group label="Kind" all={["issue", "own", "pullRequest", "session"] as const satisfies readonly RoostCard["kind"][]} value={value.kinds} labelOf={(v) => KIND_LABEL[v]} onChange={(next) => set("kinds", next)} />
        <Group label="State" all={["needsYou", "active", "idle"] as const satisfies readonly CardState[]} value={value.states} labelOf={(v) => STATE_LABEL[v]} onChange={(next) => set("states", next)} />
        <Group label="Last activity" all={["today", "week", "older"] as const satisfies readonly Recency[]} value={value.recency} labelOf={(v: Recency) => RECENCY_LABEL[v]} onChange={(next) => set("recency", next)} />
      </Popover>
    </>
  );
}

/** What is on, as chips that can be removed one by one, with how many cards are left. */
export function RoostFilterChips({ board, value, onChange, count }: { board: Board; value: Filters; onChange: (next: Filters) => void; count: number }) {
  const on = chips(board, value);
  if (!on.length) return null;
  return (
    <Box role="group" aria-label="Filters on" sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.75 }}>
      {on.map((c) => (
        <Box
          key={c.key}
          component="button"
          type="button"
          aria-label={`Remove filter: ${c.label}`}
          onClick={() => onChange(c.clear)}
          sx={{
            display: "flex", alignItems: "center", gap: 0.5, height: 28, pl: 1.25, pr: 0.75, borderRadius: "14px",
            border: `1px solid ${cssVar.accent}`, bgcolor: cssVar.accentSoft, color: cssVar.label, font: "inherit", fontSize: typeScale.small, fontWeight: 600, cursor: "pointer",
            "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: 1 },
          }}
        >
          {c.label}
          <Box component="span" aria-hidden sx={{ fontSize: 15, lineHeight: 1 }}>
            ×
          </Box>
        </Box>
      ))}
      <Button size="small" onClick={() => onChange(NO_FILTERS)}>
        Clear all
      </Button>
      <Typography role="status" sx={{ ...NOTE, fontVariantNumeric: "tabular-nums" }}>
        {count === 1 ? "1 card" : `${count} cards`}
      </Typography>
    </Box>
  );
}
