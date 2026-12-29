import { PipScene } from "../art/PipScene";
import { useEffect, useState } from "react";
import { Box, Button, FormControlLabel, IconButton, InputBase, Switch, Tooltip, Typography } from "@mui/material";
import DeleteIcon from "@mui/icons-material/DeleteOutlineRounded";
import { api, type Memory, type MemorySettings } from "../api";
import { formatWhen } from "../ui/format";

const MAX_ABOUT = 4000;
const MAX_NAME = 60;

function PersonalField({
  label,
  help,
  value,
  onChange,
  onBlur,
  placeholder,
  single = false,
}: {
  label: string;
  help: string;
  value: string;
  onChange: (v: string) => void;
  onBlur: () => void;
  placeholder: string;
  /** One line, such as a name. */
  single?: boolean;
}) {
  return (
    <Box>
      <Typography component="label" htmlFor={`mem-${label}`} sx={{ display: "block", fontSize: 15, fontWeight: 600 }}>
        {label}
      </Typography>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 0.75 }}>{help}</Typography>
      <InputBase
        id={`mem-${label}`}
        multiline={!single}
        minRows={single ? undefined : 3}
        maxRows={single ? undefined : 10}
        value={value}
        onChange={(e) => onChange(e.target.value.slice(0, single ? MAX_NAME : MAX_ABOUT))}
        onKeyDown={single ? (e) => e.key === "Enter" && (e.target as HTMLInputElement).blur() : undefined}
        onBlur={onBlur}
        placeholder={placeholder}
        sx={{
          width: single ? 320 : "100%",
          maxWidth: "100%",
          fontSize: 15,
          lineHeight: 1.5,
          p: 1.25,
          borderRadius: "8px",
          border: "0.5px solid var(--oh-separator)",
          bgcolor: "var(--oh-content)",
          "&.Mui-focused": { boxShadow: "0 0 0 3px var(--oh-accent-ring)" },
          "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 },
        }}
      />
    </Box>
  );
}

function MemoryRow({ memory, onSave, onDelete }: { memory: Memory; onSave: (text: string) => void; onDelete: () => void }) {
  const [text, setText] = useState(memory.text);
  useEffect(() => setText(memory.text), [memory.text]);
  return (
    <Box
      role="listitem"
      sx={{ display: "flex", alignItems: "center", gap: 1, py: 0.5, borderBottom: "0.5px solid var(--oh-separator)", "&:hover .oh-del": { opacity: 1 } }}
    >
      <InputBase
        value={text}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => text.trim() && text.trim() !== memory.text && onSave(text.trim())}
        onKeyDown={(e) => {
          if (e.key === "Enter") (e.target as HTMLInputElement).blur();
          if (e.key === "Escape") setText(memory.text);
        }}
        inputProps={{ "aria-label": `Memory: ${memory.text}` }}
        sx={{ flex: 1, fontSize: 15 }}
      />
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", flexShrink: 0 }}>
        {memory.conversationId ? "Suggested" : "Added"} {formatWhen(memory.createdAt)}
      </Typography>
      <Tooltip title="Forget">
        <IconButton className="oh-del" size="small" aria-label={`Forget: ${memory.text}`} onClick={onDelete} sx={{ opacity: 0.4 }}>
          <DeleteIcon fontSize="small" />
        </IconButton>
      </Tooltip>
    </Box>
  );
}

/** Settings › Memory: About you, how you like answers, and memories. */
export function MemorySection({ fixture }: { fixture?: { settings: MemorySettings; memories: Memory[] } } = {}) {
  const [settings, setSettings] = useState<MemorySettings | null>(fixture?.settings ?? null);
  const [saved, setSaved] = useState<MemorySettings | null>(fixture?.settings ?? null);
  const [memories, setMemories] = useState<Memory[]>(fixture?.memories ?? []);
  const [adding, setAdding] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);

  const reload = () =>
    api
      .listMemories()
      .then(setMemories)
      .catch(() => {});
  useEffect(() => {
    if (fixture) return;
    api
      .getMemorySettings()
      .then((s) => {
        setSettings(s);
        setSaved(s);
      })
      .catch(() => {});
    void reload();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (!settings) return null;

  const save = (next: MemorySettings) => {
    setSettings(next);
    if (saved && JSON.stringify(next) === JSON.stringify(saved)) return;
    setError(null);
    api
      .saveMemorySettings(next)
      .then((s) => {
        setSaved(s);
        setSettings(s);
      })
      .catch((e) => setError(String(e)));
  };
  const act = (p: Promise<unknown>) =>
    p
      .then(() => {
        setError(null);
        return reload();
      })
      .catch((e) => setError(String(e)));

  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 2.5, maxWidth: 640 }}>
      <Typography variant="body2" color="text.secondary">
        Every chat, Quick Ask included, reads this before your first message. It stays on this Mac and goes only to the
        model you are chatting with. Open Library, then Memory, to pin, scope, or search what is kept.
      </Typography>
      <PersonalField
        single
        label="What should I call you?"
        help="The home screen greets you by it now and then, and models use it."
        placeholder="Your first name"
        value={settings.name ?? ""}
        onChange={(v) => setSettings({ ...settings, name: v })}
        onBlur={() => save(settings)}
      />
      <PersonalField
        label="About you"
        help="What should every model know about you?"
        placeholder="For example: I'm a developer advocate at a database company. I work in TypeScript and Rust on a Mac."
        value={settings.aboutYou}
        onChange={(v) => setSettings({ ...settings, aboutYou: v })}
        onBlur={() => save(settings)}
      />
      <PersonalField
        label="How you like answers"
        help="Tone, length, format."
        placeholder="For example: Short and direct. Use Material UI, never Tailwind. Write docs in Markdown."
        value={settings.style}
        onChange={(v) => setSettings({ ...settings, style: v })}
        onBlur={() => save(settings)}
      />

      <Box sx={{ pt: 1, borderTop: "0.5px solid var(--oh-separator)" }}>
        <Typography component="h3" sx={{ fontSize: 17, fontWeight: 700, mb: 1, display: "flex", alignItems: "center", gap: 1 }}>
          <PipScene scene="memory" />
          Memories
        </Typography>
        <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
          <FormControlLabel
            control={<Switch checked={settings.useMemories} onChange={(e) => save({ ...settings, useMemories: e.target.checked })} />}
            label={<Typography sx={{ fontSize: 15 }}>Use memories in chats</Typography>}
          />
          <FormControlLabel
            disabled={!settings.useMemories}
            control={<Switch checked={settings.suggest} onChange={(e) => save({ ...settings, suggest: e.target.checked })} />}
            label={
              <Box>
                <Typography sx={{ fontSize: 15 }}>Let models suggest memories</Typography>
                <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                  When you mention something lasting, the model can ask to remember it. You approve each one.
                </Typography>
              </Box>
            }
          />
          <FormControlLabel
            control={<Switch checked={settings.pastChats ?? true} onChange={(e) => save({ ...settings, pastChats: e.target.checked })} />}
            label={
              <Box>
                <Typography sx={{ fontSize: 15 }}>Look back at past chats</Typography>
                <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                  Pip knows your recent chats by title and can search and read earlier ones. Chats you keep out of dreams stay out of this too, and cloud
                  models get none of it unless you allow it in their settings.
                </Typography>
              </Box>
            }
          />
        </Box>

        <Box role="list" aria-label="Memories" sx={{ mt: 1.5 }}>
          {memories.length === 0 && (
            <Typography sx={{ py: 1.5, fontSize: 15, color: "var(--oh-label-3)" }}>
              No memories yet. Add one below, or approve one when a model suggests it.
            </Typography>
          )}
          {memories.map((m) => (
            <MemoryRow key={m.id} memory={m} onSave={(text) => void act(api.updateMemory(m.id, text))} onDelete={() => void act(api.deleteMemory(m.id))} />
          ))}
        </Box>
        <Box
          component="form"
          onSubmit={(e) => {
            e.preventDefault();
            if (!adding.trim()) return;
            void act(api.addMemory(adding.trim())).then(() => setAdding(""));
          }}
          sx={{ display: "flex", gap: 1, mt: 1.5 }}
        >
          <InputBase
            value={adding}
            onChange={(e) => setAdding(e.target.value)}
            placeholder="Add a memory, such as: Prefers metric units."
            inputProps={{ "aria-label": "New memory" }}
            sx={{ flex: 1, fontSize: 15, px: 1.25, py: 0.5, borderRadius: "8px", border: "0.5px solid var(--oh-separator)", bgcolor: "var(--oh-content)" }}
          />
          <Button type="submit" size="small" variant="contained" disableElevation disabled={!adding.trim()}>
            Add
          </Button>
        </Box>
        {error && (
          <Typography role="alert" sx={{ mt: 1, fontSize: 13, color: "var(--oh-red)" }}>
            {error}
          </Typography>
        )}
        {memories.length > 0 && (
          <Box sx={{ mt: 2 }}>
            {confirmClear ? (
              <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                <Typography sx={{ fontSize: 13 }}>Forget all {memories.length} memories?</Typography>
                <Button size="small" color="error" onClick={() => void act(api.clearMemories()).then(() => setConfirmClear(false))}>
                  Forget All
                </Button>
                <Button size="small" onClick={() => setConfirmClear(false)}>
                  Cancel
                </Button>
              </Box>
            ) : (
              <Button size="small" color="inherit" onClick={() => setConfirmClear(true)}>
                Forget All…
              </Button>
            )}
          </Box>
        )}
      </Box>
    </Box>
  );
}
