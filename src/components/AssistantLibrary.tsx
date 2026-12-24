import { useCallback, useEffect, useRef, useState } from "react";
import { Box, Button, ButtonBase, Collapse, MenuItem, Select, Switch, TextField, Typography } from "@mui/material";
import AddIcon from "@mui/icons-material/AddRounded";
import ChevronIcon from "@mui/icons-material/ExpandMoreRounded";
import FileIcon from "@mui/icons-material/InsertDriveFileOutlined";
import ImageIcon from "@mui/icons-material/ImageOutlined";
import NoteIcon from "@mui/icons-material/EditNoteRounded";
import PdfIcon from "@mui/icons-material/PictureAsPdfOutlined";
import TextIcon from "@mui/icons-material/DescriptionOutlined";
import { api, modelName, type AssistantFile, type AssistantShelf } from "../api";
import { droppedFiles, estimateTokens, formatTokens, MAX_FILE_BYTES } from "../ui/files";
import { readAsDataUrl } from "../ui/images";

interface Props {
  /** The assistant's id. It has to be saved before it can be given files. */
  id: string;
  name: string;
  /** The model that answers for it, which sets how much it can read each time. */
  model: string;
  /** Whether it may keep files here itself. */
  mayKeep: boolean;
  onMayKeep: (on: boolean) => void;
  onCount?: (files: number) => void;
  /** For previews: what to show instead of asking the app, and the file that is open. */
  fixture?: AssistantShelf & { open?: string; text?: string };
}

const quiet = { fontSize: 13, lineHeight: 1.4, color: "var(--oh-label-2)" };
const say = (e: unknown) => String(e).replace(/^Error: /, "");
const tokens = (chars: number) => estimateTokens("x".repeat(chars));

const ICONS = { text: TextIcon, pdf: PdfIcon, image: ImageIcon, other: FileIcon };

/** A file name for a note, from its title. */
const noteName = (title: string) => `${title.replace(/[\\/:]/g, "-").trim()}.md`;

function FileRow({ file, fits, name, startOpen, load, onSet, onRemove, onShow }: {
  file: AssistantFile;
  /** Whether the model has room for it with every message. */
  fits: boolean;
  name: string;
  startOpen: boolean;
  load: () => Promise<string>;
  onSet: (note: string, always: boolean) => void;
  onRemove: () => void;
  onShow: () => void;
}) {
  const [open, setOpen] = useState(startOpen);
  const [removing, setRemoving] = useState(false);
  const [text, setText] = useState<string | null>(null);
  const [note, setNote] = useState(file.note);
  const Icon = ICONS[file.kind];
  const readable = file.chars > 0;

  useEffect(() => setNote(file.note), [file.note]);
  const latest = useRef(load);
  latest.current = load;
  useEffect(() => {
    if (!open || !readable) return;
    let live = true;
    latest.current().then(
      (t) => live && setText(t),
      (e) => live && setText(say(e)),
    );
    return () => {
      live = false;
    };
  }, [open, readable, file.chars, file.addedAt]);

  const about = file.note || file.summary;
  return (
    <Box component="li" sx={{ borderTop: "0.5px solid var(--oh-separator)" }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
        <ButtonBase
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          sx={{ flex: 1, minWidth: 0, justifyContent: "flex-start", textAlign: "left", gap: 1.25, py: 1, borderRadius: "6px", fontFamily: "inherit", "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } }}
        >
          <Icon sx={{ fontSize: 21, color: "var(--oh-label-2)", flexShrink: 0 }} />
          <Box sx={{ minWidth: 0, flex: 1 }}>
            <Typography noWrap sx={{ fontSize: 15, lineHeight: 1.35 }}>
              {file.name}
            </Typography>
            <Typography noWrap sx={quiet}>
              {about || (readable ? formatTokens(tokens(file.chars)) : "Say what this is")}
            </Typography>
          </Box>
          <ChevronIcon sx={{ fontSize: 19, color: "var(--oh-label-3)", transform: open ? "rotate(180deg)" : "none", transition: "transform 120ms" }} />
        </ButtonBase>
        {readable ? (
          <Select
            size="small"
            variant="standard"
            disableUnderline
            value={file.always ? "always" : "needed"}
            onChange={(e) => onSet(file.note, e.target.value === "always")}
            inputProps={{ "aria-label": `When ${name} reads ${file.name}` }}
            sx={{ width: 142, flexShrink: 0, fontSize: 13.5, color: "var(--oh-label-2)" }}
          >
            <MenuItem value="always">Every message</MenuItem>
            <MenuItem value="needed">When needed</MenuItem>
          </Select>
        ) : (
          <Typography sx={{ ...quiet, width: 142, flexShrink: 0, fontSize: 13.5 }}>To hand over</Typography>
        )}
      </Box>
      {file.always && !fits && (
        <Typography role="note" sx={{ ...quiet, pl: 4.25, pb: 1, color: "var(--oh-orange)" }}>
          Too long to read every time on this model, so {name} looks it up.
        </Typography>
      )}
      <Collapse in={open} unmountOnExit>
        <Box sx={{ pl: 4.25, pb: 1.75, display: "flex", flexDirection: "column", gap: 1.25 }}>
          <TextField
            size="small"
            label="What is it, and when does it matter?"
            placeholder="How we write to customers"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            onBlur={() => note.trim() !== file.note && onSet(note, file.always)}
            slotProps={{ htmlInput: { maxLength: 300 } }}
          />
          {readable ? (
            <Box>
              <Typography sx={{ ...quiet, mb: 0.5 }}>
                What {name} reads · {formatTokens(tokens(file.chars))}
                {file.truncated ? ", cut short" : ""}
              </Typography>
              <Box
                tabIndex={0}
                role="region"
                aria-label={`Text of ${file.name}`}
                className="selectable"
                sx={{ maxHeight: 180, overflowY: "auto", p: 1.25, borderRadius: "8px", bgcolor: "var(--oh-fill)", fontSize: 13.5, lineHeight: 1.5, whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}
              >
                {text === null ? "…" : text.slice(0, 20_000)}
              </Box>
            </Box>
          ) : (
            <Typography sx={quiet}>
              {name} can't read this one, but knows it's here by its name and your note, and can put a copy in a chat's folder if it may change files.
            </Typography>
          )}
          <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, ml: -0.75 }}>
            {removing ? (
              <>
                <Typography sx={{ ...quiet, flex: 1, pl: 0.75 }}>Remove {file.name} from the library?</Typography>
                <Button size="small" onClick={() => setRemoving(false)}>
                  Keep
                </Button>
                <Button size="small" color="error" onClick={onRemove}>
                  Remove
                </Button>
              </>
            ) : (
              <>
                <Button size="small" onClick={onShow}>
                  Show in Finder
                </Button>
                <Button size="small" color="error" onClick={() => setRemoving(true)}>
                  Remove…
                </Button>
              </>
            )}
          </Box>
        </Box>
      </Collapse>
    </Box>
  );
}

/** An assistant's own files: what you gave it to work from, and what it kept. */
export function AssistantLibrary({ id, name, model, mayKeep, onMayKeep, onCount, fixture }: Props) {
  const [shelf, setShelf] = useState<AssistantShelf | null>(fixture ?? null);
  const [dragging, setDragging] = useState(false);
  const [adding, setAdding] = useState<string | null>(null);
  const [said, setSaid] = useState<string | null>(null);
  const [problems, setProblems] = useState<string[]>([]);
  const [writing, setWriting] = useState(false);
  const [title, setTitle] = useState("");
  const [body, setBody] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const first = useRef<HTMLButtonElement>(null);
  // "Save and add files" goes away once pressed, and would take the focus with it.
  useEffect(() => {
    if (!document.activeElement || document.activeElement === document.body) first.current?.focus();
  }, []);
  const count = useRef(onCount);
  count.current = onCount;

  const refresh = useCallback(async () => {
    if (fixture) return;
    const next = await api.assistantLibrary(id, model || null);
    setShelf(next);
    count.current?.(next.items.length);
  }, [id, model, fixture]);

  useEffect(() => {
    refresh().catch((e) => setProblems([say(e)]));
    // Files can also be put in the folder in Finder.
    const again = () => void refresh().catch(() => {});
    window.addEventListener("focus", again);
    return () => window.removeEventListener("focus", again);
  }, [refresh]);

  const act = async (work: () => Promise<unknown>) => {
    setProblems([]);
    setSaid(null);
    try {
      await work();
      await refresh();
    } catch (e) {
      setProblems([say(e)]);
    }
  };

  const add = async (files: File[]) => {
    if (!files.length || adding) return false;
    const wrong: string[] = [];
    const replaced: string[] = [];
    setSaid(null);
    for (const file of files) {
      setAdding(file.name);
      try {
        if (file.size > MAX_FILE_BYTES) throw new Error(`${file.name} is over 32 MB.`);
        const done = await api.addAssistantFile(id, file.name, await readAsDataUrl(file));
        if (done.replaced) replaced.push(done.item.name);
      } catch (e) {
        wrong.push(say(e));
      }
    }
    setAdding(null);
    await refresh().catch((e) => wrong.push(say(e)));
    setProblems(wrong);
    if (replaced.length) setSaid(`Replaced ${replaced.join(", ")} with the new ${replaced.length > 1 ? "versions" : "version"}.`);
    return wrong.length === 0;
  };

  const addNote = async () => {
    if (await add([new File([body], noteName(title), { type: "text/markdown" })])) {
      setWriting(false);
      setTitle("");
      setBody("");
    }
  };

  const items = shelf?.items ?? [];
  const taken = items.some((f) => f.name.toLowerCase() === noteName(title).toLowerCase());
  const whole = new Set(shelf?.whole);
  const everyTime = items.filter((f) => whole.has(f.name)).reduce((n, f) => n + f.chars, 0);
  const groups = [
    { by: "person", label: "From you" },
    { by: "assistant", label: `Kept by ${name}` },
  ] as const;

  return (
    <Box
      onDragOver={(e) => {
        e.preventDefault();
        setDragging(true);
      }}
      onDragLeave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && setDragging(false)}
      onDrop={(e) => {
        e.preventDefault();
        setDragging(false);
        void add(droppedFiles(e.dataTransfer));
      }}
      sx={{ minHeight: "100%", display: "flex", flexDirection: "column", gap: 2, borderRadius: "10px", outline: dragging ? "2px dashed var(--oh-accent)" : "none", outlineOffset: 8 }}
    >
      <Box>
        <Typography component="h2" className="oh-display" sx={{ fontSize: 22, lineHeight: 1.25 }}>
          What should {name} work from?
        </Typography>
        <Typography sx={{ mt: 0.5, fontSize: 14, lineHeight: 1.45, color: "var(--oh-label-2)" }}>
          Add what you'd hand a new colleague: a style guide, past work you like, a price list, a logo. {name} has it in every chat. Files stay on this Mac.
        </Typography>
        <Box sx={{ display: "flex", gap: 1, mt: 1.5 }}>
          <Button ref={first} variant="contained" disableElevation startIcon={<AddIcon />} disabled={!!adding} onClick={() => input.current?.click()}>
            Add files
          </Button>
          <Button startIcon={<NoteIcon />} aria-expanded={writing} onClick={() => setWriting(!writing)}>
            Write a note
          </Button>
        </Box>
        <input
          ref={input}
          type="file"
          multiple
          hidden
          aria-label="Files to add"
          onChange={(e) => {
            void add(Array.from(e.target.files ?? []));
            e.target.value = "";
          }}
        />
      </Box>

      {writing && (
        <Box sx={{ display: "flex", flexDirection: "column", gap: 1.25 }}>
          <TextField size="small" autoFocus label="Title" placeholder="How we sign off" value={title} onChange={(e) => setTitle(e.target.value)} slotProps={{ htmlInput: { maxLength: 80 } }} />
          <TextField label={`What ${name} should know`} multiline minRows={3} maxRows={10} value={body} onChange={(e) => setBody(e.target.value)} />
          {taken && <Typography sx={{ ...quiet, color: "var(--oh-orange)" }}>There is a file called {noteName(title)} already. Give this one another title.</Typography>}
          <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1 }}>
            <Button onClick={() => setWriting(false)}>Cancel</Button>
            <Button variant="contained" disableElevation disabled={!title.trim() || !body.trim() || taken || !!adding} onClick={() => void addNote()}>
              Add note
            </Button>
          </Box>
        </Box>
      )}

      {(adding || said) && (
        <Typography role="status" sx={quiet}>
          {adding ? `Reading ${adding}…` : said}
        </Typography>
      )}
      {problems.map((p) => (
        <Typography key={p} role="alert" sx={{ fontSize: 14, color: "var(--oh-red)" }}>
          {p}
        </Typography>
      ))}

      {shelf && items.length === 0 && !writing && (
        <Box sx={{ py: 4, borderRadius: "10px", border: "1px dashed var(--oh-separator)", textAlign: "center" }}>
          <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)" }}>Drop files here</Typography>
          <Typography sx={{ ...quiet, color: "var(--oh-label-3)" }}>PDFs, text and code to read. Pictures and anything else to hand over.</Typography>
        </Box>
      )}

      {groups.map(({ by, label }) => {
        const mine = items.filter((f) => f.by === by);
        if (!mine.length) return null;
        return (
          <Box key={by}>
            <Typography component="h3" sx={{ fontSize: 13, fontWeight: 600, lineHeight: 1.4, color: "var(--oh-label-2)", mb: 0.5 }}>
              {label}
            </Typography>
            <Box component="ul" aria-label={label} sx={{ m: 0, p: 0, listStyle: "none" }}>
              {mine.map((f) => (
                <FileRow
                  key={f.name}
                  file={f}
                  name={name}
                  fits={whole.has(f.name)}
                  startOpen={fixture?.open === f.name}
                  load={() => (fixture ? Promise.resolve(fixture.text ?? "") : api.readAssistantFile(id, f.name))}
                  onSet={(note, always) => void act(() => api.setAssistantFile(id, f.name, note, always))}
                  onRemove={() => void act(() => api.removeAssistantFile(id, f.name))}
                  onShow={() => void act(() => api.showAssistantFiles(id, f.name))}
                />
              ))}
            </Box>
          </Box>
        );
      })}

      {shelf && items.length > 0 && (
        <Typography sx={quiet}>
          {everyTime
            ? `${name} reads ${formatTokens(tokens(everyTime))} of this with every message${model ? `, out of ${formatTokens(tokens(shelf.room))} that ${modelName(model)} has room for` : ""}. The rest is looked up when it matters.`
            : `Nothing here is read with every message. ${name} looks things up when they matter.`}
        </Typography>
      )}

      <Box component="label" sx={{ display: "flex", alignItems: "center", py: 1, borderTop: "0.5px solid var(--oh-separator)", cursor: "pointer" }}>
        <Box sx={{ flex: 1 }}>
          <Typography sx={{ fontSize: 15, lineHeight: 1.35 }}>Let {name} keep files here</Typography>
          <Typography sx={quiet}>It asks you first. In a chat, say "keep this in your library".</Typography>
        </Box>
        <Switch checked={mayKeep} onChange={(e) => onMayKeep(e.target.checked)} slotProps={{ input: { "aria-label": `Let ${name} keep files here` } }} />
      </Box>
    </Box>
  );
}
