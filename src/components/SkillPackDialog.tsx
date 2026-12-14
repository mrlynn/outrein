import { useEffect, useMemo, useState } from "react";
import {
  Alert,
  Box,
  Button,
  Checkbox,
  Chip,
  CircularProgress,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Link,
  TextField,
  Typography,
} from "@mui/material";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, type PackCandidate, type PackManifest, type PackPreview } from "../api";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 12 };

/** Packs people ask for by name. Any GitHub repository with SKILL.md folders works. */
export const SUGGESTED_PACKS: { label: string; source: string; note: string }[] = [
  { label: "gstack", source: "garrytan/gstack", note: "Garry Tan · /review /qa /ship" },
  { label: "pstack", source: "https://github.com/cursor/plugins/tree/main/pstack", note: "Lauren Tan · /tdd /interrogate" },
  { label: "mattpocock/skills", source: "mattpocock/skills", note: "Matt Pocock · /code-review /tdd" },
];

interface Props {
  open: boolean;
  onClose: () => void;
  onInstalled?: (pack: PackManifest) => void;
  /** The chat's folder, so clashes with its skills are named. */
  workspace?: string | null;
  /** Show the newest commit of this installed pack instead of asking for one. */
  updateId?: string | null;
  /** A fixed preview for the screenshot harness and tests. Nothing is fetched or saved. */
  fixture?: PackPreview;
  /** Text shown for every file when `fixture` is set. */
  fixtureFile?: string;
}

function kb(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

/** The SKILL.md (or command file) path of a candidate, relative to the pack. */
export function mainFile(c: PackCandidate): string {
  if (c.kind === "command") return c.path;
  return c.path ? `${c.path}/SKILL.md` : "SKILL.md";
}

/**
 * Install a skill pack from GitHub: look it up, read what it holds, pick
 * skills, install. Nothing in a pack runs; this dialog is where the person
 * sees the third-party text before the model ever does.
 */
export function SkillPackDialog({ open, onClose, onInstalled, workspace = null, updateId = null, fixture, fixtureFile }: Props) {
  const [source, setSource] = useState("");
  const [preview, setPreview] = useState<PackPreview | null>(fixture ?? null);
  const [picked, setPicked] = useState<Set<string>>(() => new Set(fixture?.skills.filter((c) => c.selected).map((c) => c.name)));
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [viewing, setViewing] = useState<{ candidate: PackCandidate; file: string; text: string | null } | null>(null);

  const load = (p: PackPreview) => {
    setPreview(p);
    setPicked(new Set(p.skills.filter((c) => c.selected).map((c) => c.name)));
  };

  useEffect(() => {
    if (!open || fixture || !updateId) return;
    setBusy("Looking for the newest version…");
    setError(null);
    api
      .previewSkillPackUpdate(updateId, workspace)
      .then(load)
      .catch((e: unknown) => setError(String(e)))
      .finally(() => setBusy(null));
  }, [open, updateId, workspace, fixture]);

  const close = () => {
    if (preview && !fixture) void api.discardSkillPack(preview.staging).catch(() => {});
    setPreview(null);
    setViewing(null);
    setError(null);
    setSource("");
    onClose();
  };

  const lookUp = async (input: string) => {
    if (fixture) return;
    setError(null);
    setBusy("Downloading from GitHub…");
    try {
      load(await api.previewSkillPack(input, workspace));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const install = async () => {
    if (!preview) return;
    if (fixture) {
      close();
      return;
    }
    setBusy("Installing…");
    setError(null);
    try {
      const pack = await api.installSkillPack(preview.staging, [...picked]);
      setPreview(null);
      onInstalled?.(pack);
      close();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(null);
    }
  };

  const view = async (candidate: PackCandidate, rel?: string) => {
    if (!preview) return;
    const file = rel ? (candidate.path ? `${candidate.path}/${rel}` : rel) : mainFile(candidate);
    setViewing({ candidate, file, text: null });
    if (fixture) {
      setViewing({ candidate, file, text: fixtureFile ?? "" });
      return;
    }
    try {
      setViewing({ candidate, file, text: await api.readSkillPackFile(preview.staging, file) });
    } catch (e) {
      setViewing({ candidate, file, text: `Could not read ${file}: ${String(e)}` });
    }
  };

  const chosen = useMemo(() => preview?.skills.filter((c) => picked.has(c.name)) ?? [], [preview, picked]);
  const flagged = chosen.filter((c) => c.notes.length > 0).length;
  const toggle = (name: string, on: boolean) =>
    setPicked((prev) => {
      const next = new Set(prev);
      if (on) next.add(name);
      else next.delete(name);
      return next;
    });

  const title = preview
    ? preview.updateOf
      ? `Update ${preview.name}`
      : `Install ${preview.name}`
    : updateId
      ? "Update skill pack"
      : "Add skills from GitHub";

  return (
    <Dialog open={open} onClose={close} maxWidth="md" fullWidth aria-labelledby="skill-pack-title">
      <DialogTitle id="skill-pack-title">{viewing ? viewing.file : title}</DialogTitle>
      <DialogContent dividers sx={{ minHeight: 360 }}>
        {viewing ? (
          <Box>
            {viewing.candidate.files.length > 0 && (
              <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap", mb: 1 }} aria-label="Files in this skill">
                <Chip size="small" label="SKILL.md" onClick={() => void view(viewing.candidate)} variant={viewing.file === mainFile(viewing.candidate) ? "filled" : "outlined"} />
                {viewing.candidate.files.slice(0, 40).map((f) => (
                  <Chip
                    key={f}
                    size="small"
                    label={f}
                    variant={viewing.file.endsWith(`/${f}`) || viewing.file === f ? "filled" : "outlined"}
                    color={viewing.candidate.scripts.includes(f) ? "warning" : "default"}
                    onClick={() => void view(viewing.candidate, f)}
                  />
                ))}
              </Box>
            )}
            {viewing.text === null ? (
              <CircularProgress size={20} />
            ) : (
              <Box
                component="pre"
                aria-label="File text"
                sx={{ ...mono, whiteSpace: "pre-wrap", wordBreak: "break-word", m: 0, p: 1.5, borderRadius: 1, bgcolor: "action.hover", maxHeight: 460, overflow: "auto" }}
              >
                {viewing.text}
              </Box>
            )}
          </Box>
        ) : !preview ? (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
            <Typography variant="body2" color="text.secondary">
              Paste a GitHub repository, or a link to a folder in one, that holds skills: folders with a SKILL.md, the format
              Claude Code, Cursor and Codex use. Slash commands in a <Box component="span" sx={mono}>commands</Box> folder come
              along too. You see everything before anything is installed.
            </Typography>
            <TextField
              autoFocus
              size="small"
              label="Repository"
              placeholder="owner/repo or https://github.com/owner/repo/tree/main/folder"
              value={source}
              disabled={!!busy}
              onChange={(e) => setSource(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && source.trim()) void lookUp(source);
              }}
              slotProps={{ htmlInput: { spellCheck: false, style: mono } }}
            />
            {!updateId && (
              <Box>
                <Typography variant="caption" color="text.secondary">
                  Popular packs
                </Typography>
                <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap", mt: 0.5 }}>
                  {SUGGESTED_PACKS.map((p) => (
                    <Chip
                      key={p.source}
                      label={`${p.label} · ${p.note}`}
                      variant="outlined"
                      disabled={!!busy}
                      onClick={() => {
                        setSource(p.source);
                        void lookUp(p.source);
                      }}
                    />
                  ))}
                </Box>
              </Box>
            )}
            {busy && (
              <Box sx={{ display: "flex", gap: 1, alignItems: "center" }}>
                <CircularProgress size={16} />
                <Typography variant="body2">{busy}</Typography>
              </Box>
            )}
          </Box>
        ) : (
          <Box>
            <Box sx={{ display: "flex", gap: 1, alignItems: "baseline", flexWrap: "wrap" }}>
              <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
                {preview.name}
              </Typography>
              {preview.author && (
                <Typography variant="body2" color="text.secondary">
                  by {preview.author}
                </Typography>
              )}
              <Link
                component="button"
                variant="body2"
                sx={mono}
                onClick={() => {
                  if (!fixture) void openUrl(preview.url).catch(() => {});
                }}
              >
                {preview.url.replace("https://", "")}
              </Link>
              <Typography variant="caption" color="text.secondary" sx={mono} title={preview.sha}>
                {preview.gitRef} @ {preview.sha.slice(0, 7)}
                {preview.updateOf ? ` (installed: ${preview.updateOf.slice(0, 7)})` : ""}
              </Typography>
            </Box>
            {preview.description && (
              <Typography variant="body2" color="text.secondary" sx={{ mt: 0.5 }}>
                {preview.description}
              </Typography>
            )}
            <Alert severity="info" sx={{ my: 1.5 }}>
              These are someone else’s instructions for an AI agent. Read the ones you install. Nothing in the pack runs when
              it is installed or loaded, and its scripts run only if the model asks to run one and you approve it. Skills
              install as slash commands; switch one to “Model can pick” in Settings to list it in the system prompt.
            </Alert>
            <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 1 }}>
              <Typography variant="body2" sx={{ flex: 1 }}>
                {preview.skills.length} {preview.skills.length === 1 ? "skill" : "skills"} found
                {preview.agents > 0 && ` · ${preview.agents} subagent ${preview.agents === 1 ? "definition" : "definitions"} not imported`}
                {preview.skipped.length > 0 && ` · ${preview.skipped.length} binary or large files left out`}
              </Typography>
              <Button size="small" onClick={() => setPicked(new Set(preview.skills.map((c) => c.name)))}>
                Select all
              </Button>
              <Button size="small" onClick={() => setPicked(new Set())}>
                Select none
              </Button>
            </Box>
            <Box role="list" aria-label="Skills in the pack" sx={{ display: "flex", flexDirection: "column", gap: 0.75 }}>
              {preview.skills.map((c) => (
                <Box
                  key={c.name}
                  role="listitem"
                  className="oh-card"
                  sx={{ p: 1, display: "flex", gap: 1, alignItems: "flex-start", "&:hover": { transform: "none" } }}
                >
                  <Checkbox
                    size="small"
                    checked={picked.has(c.name)}
                    onChange={(e) => toggle(c.name, e.target.checked)}
                    slotProps={{ input: { "aria-label": `Install ${c.name}` } }}
                    sx={{ p: 0.5 }}
                  />
                  <Box sx={{ flex: 1, minWidth: 0 }}>
                    <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, flexWrap: "wrap" }}>
                      <Typography sx={{ ...mono, fontSize: 13, fontWeight: 600 }}>/{c.name}</Typography>
                      {c.kind === "command" && <Chip size="small" label="Command" variant="outlined" />}
                      {c.new && <Chip size="small" label="New" color="success" variant="outlined" />}
                      {c.scripts.length > 0 && (
                        <Chip size="small" color="warning" variant="outlined" label={`${c.scripts.length} ${c.scripts.length === 1 ? "script" : "scripts"}`} />
                      )}
                      <Typography variant="caption" color="text.secondary">
                        {c.files.length > 0 ? `${c.files.length + 1} files · ` : ""}
                        {kb(c.bytes)}
                      </Typography>
                    </Box>
                    <Typography variant="body2" color="text.secondary" sx={{ mt: 0.25 }}>
                      {c.description}
                    </Typography>
                    {c.notes.length > 0 && (
                      <Box component="ul" sx={{ m: 0, mt: 0.5, pl: 2.5 }} aria-label={`Notes for ${c.name}`}>
                        {c.notes.map((n) => (
                          <Typography key={n} component="li" variant="caption" sx={{ color: "var(--oh-orange, #b26a00)", display: "list-item" }}>
                            {n}
                          </Typography>
                        ))}
                      </Box>
                    )}
                    {c.conflict && (
                      <Typography variant="caption" sx={{ display: "block", mt: 0.25, color: "var(--oh-red)" }}>
                        {c.conflict}
                      </Typography>
                    )}
                  </Box>
                  <Button size="small" onClick={() => void view(c)}>
                    Read
                  </Button>
                </Box>
              ))}
            </Box>
          </Box>
        )}
        {error && (
          <Typography variant="body2" sx={{ mt: 1.5, color: "var(--oh-red)" }} role="alert">
            {error}
          </Typography>
        )}
      </DialogContent>
      <DialogActions>
        {viewing ? (
          <Button onClick={() => setViewing(null)}>Back to the list</Button>
        ) : (
          <>
            {preview && (
              <Typography variant="caption" color="text.secondary" sx={{ flex: 1, pl: 1 }}>
                {chosen.length} of {preview.skills.length} selected · {kb(chosen.reduce((sum, c) => sum + c.bytes, 0))}
                {flagged > 0 && ` · ${flagged} with notes`}
              </Typography>
            )}
            <Button onClick={close}>Cancel</Button>
            {preview ? (
              <Button variant="contained" disabled={chosen.length === 0 || !!busy} onClick={() => void install()}>
                {busy ?? (preview.updateOf ? `Update ${chosen.length}` : `Install ${chosen.length}`)}
              </Button>
            ) : (
              <Button variant="contained" disabled={!source.trim() || !!busy} onClick={() => void lookUp(source)}>
                Look up
              </Button>
            )}
          </>
        )}
      </DialogActions>
    </Dialog>
  );
}
