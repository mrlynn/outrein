import { useState } from "react";
import { Box, Button, Checkbox, Dialog, DialogActions, DialogContent, DialogTitle, IconButton, InputBase, LinearProgress, Tooltip, Typography } from "@mui/material";
import RemoveIcon from "@mui/icons-material/CloseRounded";
import type { Meeting, MeetingItem, MeetingItemKind, MeetingNotes as Notes } from "../api";
import { cssVar, icon, radius, typeScale } from "../design/tokens";
import { stamp } from "../ui/listen";
import { appName, howLong, startTime } from "../ui/meetings";
import { notesText, progress, SECTIONS, underway } from "../ui/meetingNotes";
import { SectionHeader } from "./design";

const NOTE = { fontSize: typeScale.small, lineHeight: 1.45, color: cssVar.label2 } as const;
const TEXT = { fontSize: typeScale.body, lineHeight: 1.5, overflowWrap: "anywhere" } as const;

/** How far Pip is, in the colour of things that go on by themselves. */
export function NotesProgress({ notes }: { notes: Pick<Notes, "state" | "partsDone" | "partsTotal"> }) {
  return (
    <Box role="status">
      <Typography sx={{ ...NOTE, fontWeight: 600, color: cssVar.lamp }}>{progress(notes)}</Typography>
      {notes.state === "writing" && notes.partsTotal > 1 && (
        <LinearProgress
          variant="determinate"
          value={(100 * notes.partsDone) / notes.partsTotal}
          aria-label="Notes written"
          sx={{ my: 0.75, maxWidth: 360, height: 4, borderRadius: 2, bgcolor: cssVar.fill, "& .MuiLinearProgress-bar": { bgcolor: "var(--oh-lamp-mark)" } }}
        />
      )}
    </Box>
  );
}

function Time({ at, onMoment }: { at: number | null; onMoment: (at: number) => void }) {
  if (at === null)
    return (
      <Tooltip title="Pip couldn't find the moment this was said, so check it before you rely on it.">
        <Box component="span" tabIndex={0} sx={{ fontSize: typeScale.small, color: cssVar.label2, textDecoration: "underline dotted" }}>
          check this
        </Box>
      </Tooltip>
    );
  return (
    <Box
      component="button"
      type="button"
      aria-label={`Show ${stamp(at)} in the transcript`}
      onClick={() => onMoment(at)}
      sx={{ all: "unset", px: 0.75, cursor: "pointer", borderRadius: `${radius.xs}px`, bgcolor: cssVar.fill, color: cssVar.accent, fontSize: typeScale.small, fontWeight: 500, fontVariantNumeric: "tabular-nums", "&:hover": { bgcolor: cssVar.fill2 }, "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}` } }}
    >
      {stamp(at)}
    </Box>
  );
}

function Line({ item, onMoment, onTick }: { item: MeetingItem; onMoment: (at: number) => void; onTick: (item: MeetingItem, done: boolean) => void }) {
  const todo = item.kind === "todo";
  return (
    <Box component="li" sx={{ display: "flex", alignItems: "flex-start", gap: 1, py: 0.4 }}>
      {todo && <Checkbox size="small" checked={item.done} onChange={(e) => onTick(item, e.target.checked)} slotProps={{ input: { "aria-label": item.text } }} sx={{ p: 0, mt: "1px" }} />}
      <Typography component="div" sx={{ ...TEXT, ...(item.done && { color: cssVar.label2 }) }}>
        {todo && <b>{item.owner ?? "No owner named"}: </b>}
        <Box component="span" sx={{ textDecoration: item.done ? "line-through" : "none" }}>
          {item.text}
        </Box>
        {item.due && (
          <Box component="span" sx={NOTE}>
            {" "}
            {item.due}
          </Box>
        )}
        {" "}
        <Time at={item.at} onMoment={onMoment} />
      </Typography>
    </Box>
  );
}

/** The notes as fields. Every line can be changed or taken out, and each part can get more. */
function Editor({ items, onSave, onCancel }: { items: MeetingItem[]; onSave: (items: MeetingItem[]) => void; onCancel: () => void }) {
  const [draft, setDraft] = useState(() => items.map((item, key) => ({ ...item, key })));
  const change = (key: number, over: Partial<MeetingItem>) => setDraft((d) => d.map((i) => (i.key === key ? { ...i, ...over } : i)));
  const add = (kind: MeetingItemKind) =>
    setDraft((d) => [...d, { id: 0, kind, text: "", owner: null, due: null, at: null, done: false, key: Math.max(-1, ...d.map((i) => i.key)) + 1 }]);
  const field = { ...TEXT, px: 1, py: 0.25, borderRadius: `${radius.xs}px`, bgcolor: cssVar.fill, "&.Mui-focused": { boxShadow: `0 0 0 3px ${cssVar.accentRing}` } } as const;
  // Notes with no summary still offer a place to write one.
  const summary = draft.find((i) => i.kind === "summary");
  return (
    <Box
      component="form"
      aria-label="Edit the notes"
      onSubmit={(e) => {
        e.preventDefault();
        onSave(draft.map(({ key: _, ...item }) => item));
      }}
    >
      {summary ? <InputBase multiline fullWidth value={summary.text} onChange={(e) => change(summary.key, { text: e.target.value })} inputProps={{ "aria-label": "Summary" }} sx={field} /> : <Button size="small" onClick={() => add("summary")}>Add a summary</Button>}
      {SECTIONS.map(({ kind, title, one }) => (
        <Box key={kind} component="section" aria-label={title} sx={{ mt: 2.5 }}>
          <SectionHeader>{title}</SectionHeader>
          {draft
            .filter((i) => i.kind === kind)
            .map((i) => (
              <Box key={i.key} sx={{ display: "flex", alignItems: "flex-start", gap: 0.75, mb: 0.75 }}>
                {kind === "todo" && <InputBase value={i.owner ?? ""} placeholder="Who" onChange={(e) => change(i.key, { owner: e.target.value || null })} inputProps={{ "aria-label": "Who does it", maxLength: 60 }} sx={{ ...field, width: 96, flexShrink: 0 }} />}
                <InputBase multiline fullWidth autoFocus={i.id === 0 && !i.text} value={i.text} onChange={(e) => change(i.key, { text: e.target.value })} inputProps={{ "aria-label": one }} sx={field} />
                {kind === "todo" && <InputBase value={i.due ?? ""} placeholder="When" onChange={(e) => change(i.key, { due: e.target.value || null })} inputProps={{ "aria-label": "By when", maxLength: 60 }} sx={{ ...field, width: 112, flexShrink: 0 }} />}
                <Tooltip title="Take it out">
                  <IconButton size="small" aria-label={`Take out ${i.text || "this line"}`} onClick={() => setDraft((d) => d.filter((o) => o.key !== i.key))}>
                    <RemoveIcon sx={{ fontSize: icon.md }} />
                  </IconButton>
                </Tooltip>
              </Box>
            ))}
          <Button size="small" onClick={() => add(kind)} sx={{ ml: -0.75 }}>
            {`Add ${one.toLowerCase()}`}
          </Button>
        </Box>
      ))}
      <Box sx={{ display: "flex", gap: 1, mt: 2.5 }}>
        <Button type="submit" size="small" variant="contained" disableElevation>
          Save
        </Button>
        <Button size="small" onClick={onCancel}>
          Cancel
        </Button>
      </Box>
    </Box>
  );
}

export interface MeetingNotesProps {
  meeting: Meeting;
  notes: Notes;
  /** Shows a moment in the transcript. */
  onMoment: (at: number) => void;
  onTick: (item: MeetingItem, done: boolean) => void;
  onSave: (items: MeetingItem[]) => Promise<unknown> | void;
  /** Writes them, again or for the first time. True is a yes to a model that isn't on this Mac. */
  onWrite: (anywhere: boolean) => void;
}

/** What a call came to, above anything asked about it. */
export function MeetingNotes({ meeting, notes, onMoment, onTick, onSave, onWrite }: MeetingNotesProps) {
  const [editing, setEditing] = useState(false);
  const [copied, setCopied] = useState(false);
  const [asking, setAsking] = useState(false);
  const busy = underway(notes.state);
  const written = notes.items.length > 0;
  const people = [...new Set(Object.values(meeting.names))];
  const facts = [startTime(meeting.startedAt), howLong(meeting.seconds), appName(meeting), people.length > 0 && ["You", ...people].join(", ")].filter(Boolean).join(" · ");
  const summary = notes.items.find((i) => i.kind === "summary")?.text;
  const lost = notes.edited || notes.items.some((i) => i.done);

  const copy = async () => {
    await navigator.clipboard.writeText(notesText(notes.items));
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };
  const again = () => (lost ? setAsking(true) : onWrite(false));

  return (
    <Box component="section" aria-label="Notes" sx={{ mb: 4 }}>
      <Typography sx={NOTE}>{facts}</Typography>
      {busy && (
        <Box sx={{ mt: 1.5 }}>
          <NotesProgress notes={notes} />
          <Typography sx={NOTE}>{written ? "The notes below stay until the new ones are done." : "You can do something else meanwhile. They show up here."}</Typography>
        </Box>
      )}
      {notes.state === "failed" && (
        <Box role="alert" sx={{ mt: 1.5 }}>
          <Typography sx={{ ...TEXT, color: cssVar.red }}>{notes.problem ?? "The notes couldn't be written."}</Typography>
        </Box>
      )}
      {notes.state === "stopped" && <Typography sx={{ ...TEXT, mt: 1.5 }}>You stopped the notes{notes.partsDone > 0 ? `. ${notes.partsDone} of ${notes.partsTotal} parts are done, and Pip goes on from there` : ""}.</Typography>}
      {notes.state === "held" && (
        <Box sx={{ mt: 1.5 }}>
          <Typography sx={TEXT}>This call's model runs on {notes.problem}, so Pip hasn't sent it the transcript.</Typography>
          <Typography sx={NOTE}>To keep the call on this Mac, pick a model here in the box below, then write the notes.</Typography>
        </Box>
      )}
      {!busy && notes.state !== "done" && (
        <Box sx={{ display: "flex", gap: 1, mt: 1.5 }}>
          <Button size="small" variant="contained" disableElevation onClick={() => onWrite(false)}>
            Write the notes
          </Button>
          {notes.state === "held" && (
            <Button size="small" onClick={() => onWrite(true)}>
              Send it to {notes.problem}
            </Button>
          )}
        </Box>
      )}

      {written &&
        (editing && !busy ? (
          <Box sx={{ mt: 2 }}>
            <Editor items={notes.items} onCancel={() => setEditing(false)} onSave={(items) => void Promise.resolve(onSave(items)).then(() => setEditing(false), () => {})} />
          </Box>
        ) : (
          <>
            {summary && <Typography sx={{ fontSize: typeScale.callout, lineHeight: 1.5, mt: 2 }}>{summary}</Typography>}
            {SECTIONS.map(({ kind, title }) => {
              const items = notes.items.filter((i) => i.kind === kind);
              return (
                items.length > 0 && (
                  <Box key={kind} component="section" aria-label={title} sx={{ mt: 2.5 }}>
                    <SectionHeader>{title}</SectionHeader>
                    <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0 }}>
                      {items.map((i) => (
                        <Line key={i.id} item={i} onMoment={onMoment} onTick={onTick} />
                      ))}
                    </Box>
                  </Box>
                )
              );
            })}
            {!busy && (
              <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, mt: 2.5, ml: -0.75 }}>
                <Button size="small" onClick={() => setEditing(true)}>
                  Edit
                </Button>
                <Button size="small" onClick={() => void copy()}>
                  {copied ? "Copied" : "Copy notes"}
                </Button>
                {notes.state === "done" && (
                  <Button size="small" onClick={again}>
                    Write them again
                  </Button>
                )}
              </Box>
            )}
          </>
        ))}

      <Dialog open={asking} onClose={() => setAsking(false)} maxWidth="xs" fullWidth aria-labelledby="notes-again-title">
        <DialogTitle id="notes-again-title" sx={{ fontSize: typeScale.callout }}>
          Write these notes again?
        </DialogTitle>
        <DialogContent>
          <Typography sx={TEXT}>The new notes replace these, with what you changed and ticked off.</Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setAsking(false)}>Keep These</Button>
          <Button
            variant="contained"
            disableElevation
            onClick={() => {
              setAsking(false);
              onWrite(false);
            }}
          >
            Write Them Again
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}
