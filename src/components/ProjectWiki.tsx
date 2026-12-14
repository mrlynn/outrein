import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Box, Button, Chip, Dialog, DialogActions, DialogContent, DialogTitle, InputBase, Typography } from "@mui/material";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, type WikiInfo, type WikiPage } from "../api";
import { addFiles, type ReadFile } from "../ui/files";
import { MarkdownText } from "./MessageBubble";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 12 };

/** What "Check the wiki" asks the model to do: Karpathy's lint pass. */
export const LINT_PROMPT =
  "Check the project wiki. Read index.md and the pages, then fix what you find: pages that contradict each other or the code, claims that look out of date, pages the index doesn't list, topics mentioned on several pages that deserve their own page, and missing links between pages. Update pages with wiki_write, then tell me in a few lines what you changed and what you couldn't check.";

/** What "Ingest" asks the model to do with new sources. */
export function ingestPrompt(sources: string[]): string {
  const list = sources.map((s) => `\`${s}\``).join(", ");
  return `Ingest ${list} into the project wiki. Read ${sources.length === 1 ? "it" : "each one"} with wiki_read, write a summary page under pages/sources/, then update or create the pages for the people, decisions and ideas ${sources.length === 1 ? "it touches" : "they touch"}. Note anything that contradicts what the wiki already says. Finish with a short list of the pages you changed.`;
}

interface Props {
  projectId: string;
  /** Opens a new chat in the project with this message ready to send. */
  onStartChat?: (prompt: string) => void;
  /** Fixed wiki for the preview and tests. Nothing is loaded or saved. */
  fixture?: WikiInfo;
  /** Text shown for every page when `fixture` is set. */
  fixturePage?: string;
  readFile?: ReadFile;
}

/**
 * A project's wiki: Markdown pages the agent reads before working and
 * updates as it learns, plus sources the person adds for it to ingest.
 */
export function ProjectWiki({ projectId, onStartChat, fixture, fixturePage, readFile }: Props) {
  const [wiki, setWiki] = useState<WikiInfo | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const [added, setAdded] = useState<string[]>([]);
  const [open, setOpen] = useState<{ path: string; title: string; text: string | null; editing: boolean } | null>(null);
  const [draft, setDraft] = useState("");
  const fileInput = useRef<HTMLInputElement>(null);

  const reload = useCallback(() => {
    if (fixture) return;
    api.getWiki(projectId).then(setWiki).catch((e: unknown) => setError(String(e)));
  }, [fixture, projectId]);
  useEffect(reload, [reload]);

  const groups = useMemo(() => {
    const out = new Map<string, WikiPage[]>();
    for (const p of wiki?.pages ?? []) out.set(p.category, [...(out.get(p.category) ?? []), p]);
    return [...out.entries()];
  }, [wiki]);

  const toggle = async (on: boolean) => {
    if (fixture) {
      setWiki((w) => (w ? { ...w, enabled: on } : w));
      return;
    }
    try {
      setWiki(await api.setWikiEnabled(projectId, on));
    } catch (e) {
      setError(String(e));
    }
  };

  const view = async (path: string, title: string, editing = false) => {
    setOpen({ path, title, text: null, editing });
    try {
      const text = fixture ? (path === "SCHEMA.md" ? fixture.schema : (fixturePage ?? "")) : await api.readWikiPage(projectId, path);
      setOpen({ path, title, text, editing });
      setDraft(text);
    } catch (e) {
      setOpen({ path, title, text: String(e), editing: false });
    }
  };

  const save = async () => {
    if (!open) return;
    try {
      if (!fixture) await api.saveWikiPage(projectId, open.path, draft);
      setOpen({ ...open, text: draft, editing: false });
      reload();
    } catch (e) {
      setError(String(e));
    }
  };

  const remove = async () => {
    if (!open) return;
    try {
      if (!fixture) await api.deleteWikiPage(projectId, open.path);
      setOpen(null);
      reload();
    } catch (e) {
      setError(String(e));
    }
  };

  const addSources = async (list: File[]) => {
    setError(null);
    const { files, problems } = await addFiles([], list, readFile);
    if (problems.length) setError(problems.join(" "));
    if (!files.length) return;
    try {
      const paths = fixture ? files.map((f) => `sources/${f.name}`) : await api.addWikiSources(projectId, files);
      setAdded(paths);
      reload();
    } catch (e) {
      setError(String(e));
    }
  };

  if (!wiki) return null;

  const box = { p: 1.75, borderRadius: "12px", border: "0.5px solid var(--oh-separator)", bgcolor: "var(--oh-content)" };

  if (!wiki.enabled) {
    return (
      <Box component="section" aria-label="Wiki" sx={box}>
        <Typography component="h2" sx={{ fontSize: 13, fontWeight: 650, mb: 0.25 }}>
          Wiki
        </Typography>
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
          Give the project a memory that grows. The model reads the wiki before it works and files what it learns into short
          Markdown pages: how things work, what was decided and why. A small model pays for an index and a few pages instead of
          rereading everything. You can add documents for it to digest.
        </Typography>
        <Button size="small" variant="outlined" onClick={() => void toggle(true)}>
          Start a wiki
        </Button>
        {error && (
          <Typography role="alert" sx={{ mt: 1, fontSize: 12, color: "var(--oh-red)" }}>
            {error}
          </Typography>
        )}
      </Box>
    );
  }

  return (
    <Box component="section" aria-label="Wiki" sx={box}>
      <Typography component="h2" sx={{ fontSize: 13, fontWeight: 650 }}>
        Wiki · {wiki.pages.length} {wiki.pages.length === 1 ? "page" : "pages"}
      </Typography>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.25, mx: -0.75, flexWrap: "wrap", "& .MuiButton-root": { minWidth: 0, px: 0.75 } }}>
        <Button size="small" onClick={() => fileInput.current?.click()}>
          Add sources…
        </Button>
        <Button size="small" disabled={!onStartChat || wiki.pages.length === 0} onClick={() => onStartChat?.(LINT_PROMPT)}>
          Check the wiki
        </Button>
        <Button size="small" onClick={() => void view("SCHEMA.md", "Wiki rules")}>
          Rules
        </Button>
        <Button
          size="small"
          onClick={() => {
            if (!fixture) revealItemInDir(`${wiki.dir}/index.md`).catch((e: unknown) => setError(String(e)));
          }}
        >
          Show in Finder
        </Button>
        <input
          ref={fileInput}
          type="file"
          multiple
          hidden
          aria-label="Add sources"
          onChange={(e) => {
            const list = [...(e.target.files ?? [])];
            e.target.value = "";
            void addSources(list);
          }}
        />
      </Box>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
        Chats in this project read the index and update pages as they learn. Open a page to read or edit it.
      </Typography>

      {added.length > 0 && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 1, p: 1, borderRadius: "8px", bgcolor: "var(--oh-fill, rgba(0,0,0,0.04))" }}>
          <Typography sx={{ flex: 1, fontSize: 12 }}>
            Added {added.length === 1 ? added[0] : `${added.length} sources`}. Ingesting reads {added.length === 1 ? "it" : "them"}{" "}
            and files what matters into pages.
          </Typography>
          <Button
            size="small"
            variant="contained"
            disabled={!onStartChat}
            onClick={() => {
              onStartChat?.(ingestPrompt(added));
              setAdded([]);
            }}
          >
            Ingest in a new chat
          </Button>
        </Box>
      )}

      {wiki.pages.length === 0 ? (
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
          No pages yet. Start a chat in the project, or add sources and ingest them.
        </Typography>
      ) : (
        <Box role="list" aria-label="Wiki pages" sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
          {groups.map(([category, pages]) => (
            <Box key={category}>
              <Typography sx={{ fontSize: 11, fontWeight: 600, color: "var(--oh-label-2)", textTransform: "uppercase", letterSpacing: 0.4 }}>
                {category}
              </Typography>
              {pages.map((p) => (
                <Box
                  key={p.path}
                  role="listitem"
                  component="button"
                  onClick={() => void view(p.path, p.title)}
                  sx={{
                    display: "block",
                    width: "100%",
                    textAlign: "left",
                    border: 0,
                    bgcolor: "transparent",
                    color: "inherit",
                    font: "inherit",
                    cursor: "pointer",
                    px: 0.75,
                    py: 0.5,
                    borderRadius: "6px",
                    "&:hover": { bgcolor: "var(--oh-fill, rgba(0,0,0,0.05))" },
                  }}
                >
                  <Typography component="span" sx={{ fontSize: 13, fontWeight: 550 }}>
                    {p.title}
                  </Typography>
                  {p.summary && (
                    <Typography component="span" sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
                      {" "}
                      · {p.summary}
                    </Typography>
                  )}
                </Box>
              ))}
            </Box>
          ))}
        </Box>
      )}

      {wiki.sources.length > 0 && (
        <Box sx={{ mt: 1.25 }}>
          <Typography sx={{ fontSize: 11, fontWeight: 600, color: "var(--oh-label-2)", textTransform: "uppercase", letterSpacing: 0.4, mb: 0.5 }}>
            Source files
          </Typography>
          <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap" }}>
            {wiki.sources.map((s) => (
              <Chip key={s} size="small" variant="outlined" label={s.replace("sources/", "")} onClick={() => void view(s, s)} sx={mono} />
            ))}
          </Box>
        </Box>
      )}

      {wiki.log.length > 0 && (
        <Box sx={{ mt: 1.25 }} aria-label="Recent wiki changes">
          <Typography sx={{ fontSize: 11, fontWeight: 600, color: "var(--oh-label-2)", textTransform: "uppercase", letterSpacing: 0.4, mb: 0.25 }}>
            Recent changes
          </Typography>
          {wiki.log.slice(0, 5).map((l, i) => (
            <Typography key={i} noWrap sx={{ ...mono, fontSize: 11, color: "var(--oh-label-2)" }} title={l}>
              {l}
            </Typography>
          ))}
        </Box>
      )}

      <Box sx={{ mt: 1.25 }}>
        <Button size="small" color="inherit" onClick={() => void toggle(false)} sx={{ fontSize: 11, color: "var(--oh-label-2)" }}>
          Turn off the wiki (keeps its pages)
        </Button>
      </Box>

      {error && (
        <Typography role="alert" sx={{ mt: 1, fontSize: 12, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}

      <Dialog open={!!open} onClose={() => setOpen(null)} maxWidth="md" fullWidth aria-labelledby="wiki-page-title">
        <DialogTitle id="wiki-page-title" sx={{ pb: 0.5 }}>
          {open?.title}
          <Typography component="div" sx={{ ...mono, color: "var(--oh-label-2)" }}>
            {open?.path}
          </Typography>
        </DialogTitle>
        <DialogContent dividers sx={{ minHeight: 280 }}>
          {open?.text === null ? null : open?.editing ? (
            <InputBase
              multiline
              fullWidth
              minRows={14}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              inputProps={{ "aria-label": "Page text", spellCheck: false }}
              sx={{ ...mono, fontSize: 12.5, alignItems: "flex-start" }}
            />
          ) : open?.path.startsWith("sources/") ? (
            <Box component="pre" sx={{ ...mono, whiteSpace: "pre-wrap", m: 0 }}>
              {open.text}
            </Box>
          ) : (
            <MarkdownText text={open?.text ?? ""} />
          )}
        </DialogContent>
        <DialogActions>
          {open && open.path.startsWith("pages/") && !open.editing && (
            <Button color="error" onClick={() => void remove()} sx={{ mr: "auto" }}>
              Delete page
            </Button>
          )}
          <Button onClick={() => setOpen(null)}>Close</Button>
          {open && !open.path.startsWith("sources/") && open.path !== "index.md" && open.path !== "log.md" &&
            (open.editing ? (
              <Button variant="contained" onClick={() => void save()}>
                Save
              </Button>
            ) : (
              <Button variant="contained" onClick={() => open.text !== null && setOpen({ ...open, editing: true })}>
                Edit
              </Button>
            ))}
        </DialogActions>
      </Dialog>
    </Box>
  );
}
