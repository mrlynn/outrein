import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Box, Button, Chip, InputBase, Typography } from "@mui/material";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import SearchIcon from "@mui/icons-material/SearchRounded";
import EditIcon from "@mui/icons-material/EditOutlined";
import ArticleIcon from "@mui/icons-material/ArticleOutlined";
import ListIcon from "@mui/icons-material/FormatListBulletedRounded";
import ArrowIcon from "@mui/icons-material/ArrowForwardRounded";
import { api, type WikiInfo, type WikiPage } from "../api";
import { addFiles, type ReadFile } from "../ui/files";
import { externalHref } from "../ui/externalLinks";
import { MarkdownText } from "./MessageBubble";
import { Vignette } from "../art/Engraving";
import { CARD_SX, CARD_TITLE_SX, EYEBROW_SX } from "../ui/surfaces";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 13 };
const GROUP_SX = { fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)" } as const;

/** What "Check the wiki" asks the model to do: Karpathy's lint pass. */
export const LINT_PROMPT =
  "Check the project wiki. Read index.md and the pages, then fix what you find: pages that contradict each other or the code, claims that look out of date, pages the index doesn't list, topics mentioned on several pages that deserve their own page, and missing links between pages. Update pages with wiki_write, then tell me in a few lines what you changed and what you couldn't check.";

/** What "Ingest" asks the model to do with new sources. */
export function ingestPrompt(sources: string[]): string {
  const list = sources.map((s) => `\`${s}\``).join(", ");
  return `Ingest ${list} into the project wiki. Read ${sources.length === 1 ? "it" : "each one"} with wiki_read, write a summary page under pages/sources/, then update or create the pages for the people, decisions and ideas ${sources.length === 1 ? "it touches" : "they touch"}. Note anything that contradicts what the wiki already says. Finish with a short list of the pages you changed.`;
}

/**
 * Where a link in a wiki page points, as a wiki path, or null when it leaves
 * the wiki. `game-loop.md` on `pages/components/levels.md` is
 * `pages/components/game-loop.md`; `../decisions/scoring.md` climbs a folder.
 */
export function wikiLink(from: string, href: string): string | null {
  if (!href || href.startsWith("#") || /^[a-z][a-z0-9+.-]*:/i.test(href)) return null;
  let url: URL;
  try {
    url = new URL(href, `http://wiki.invalid/${from}`);
  } catch {
    return null;
  }
  if (url.host !== "wiki.invalid") return null;
  const path = decodeURIComponent(url.pathname.replace(/^\//, ""));
  return path.endsWith(".md") || path.startsWith("sources/") ? path : null;
}

/** The page a wiki opens on: the overview when there is one. */
export function homePage(wiki: WikiInfo): string {
  const pages = wiki.pages.filter((p) => p.path !== "pages/brief.md");
  return (pages.find((p) => /overview\.md$/.test(p.path)) ?? pages[0])?.path ?? "index.md";
}

/** Loads a project's wiki (or uses a fixed one) and keeps it current. */
export function useWiki(projectId: string, fixture?: WikiInfo, enabled = true) {
  const [wiki, setWiki] = useState<WikiInfo | null>(fixture ?? null);
  const [error, setError] = useState<string | null>(null);
  const reload = useCallback(() => {
    if (fixture || !enabled) return;
    api.getWiki(projectId).then(setWiki).catch((e: unknown) => setError(String(e)));
  }, [enabled, fixture, projectId]);
  useEffect(reload, [reload]);
  return { wiki, setWiki, error, setError, reload };
}

interface Props {
  projectId: string;
  /** Opens a new chat in the project with this message ready to send. */
  onStartChat?: (prompt: string) => void;
  /** Fixed wiki for the preview and tests. Nothing is loaded or saved. */
  fixture?: WikiInfo;
  /** Text shown for every page when `fixture` is set and `fixturePages` lacks it. */
  fixturePage?: string;
  /** Text by path when `fixture` is set. */
  fixturePages?: Record<string, string>;
  readFile?: ReadFile;
  /** The page to open first; the overview when left out. */
  initialPage?: string;
}

/**
 * A project's wiki: Markdown pages the agent reads before working and updates
 * as it learns, plus sources the person adds for it to ingest. Pages on the
 * left, the open page rendered on the right; links between pages stay here.
 */
export function ProjectWiki({ projectId, onStartChat, fixture, fixturePage, fixturePages, readFile, initialPage }: Props) {
  const { wiki, setWiki, error, setError, reload } = useWiki(projectId, fixture);
  const [added, setAdded] = useState<string[]>([]);
  const [path, setPath] = useState<string | null>(initialPage ?? null);
  const [text, setText] = useState<string | null>(null);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [query, setQuery] = useState("");
  const [edits, setEdits] = useState<Record<string, string>>({});
  const fileInput = useRef<HTMLInputElement>(null);
  const reader = useRef<HTMLDivElement>(null);

  // Open the overview once the wiki is in.
  useEffect(() => {
    if (wiki?.enabled && path === null) setPath(homePage(wiki));
  }, [wiki, path]);

  useEffect(() => {
    if (!path) return;
    let live = true;
    setText(null);
    setEditing(false);
    const load = fixture
      ? Promise.resolve(edits[path] ?? (path === "SCHEMA.md" ? fixture.schema : (fixturePages?.[path] ?? fixturePage ?? "")))
      : api.readWikiPage(projectId, path);
    load
      .then((t) => {
        if (!live) return;
        setText(t);
        setDraft(t);
      })
      .catch((e: unknown) => live && setText(`_Couldn't open \`${path}\`: ${String(e).replace(/^Error: /, "")}_`));
    reader.current?.scrollTo?.({ top: 0 });
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path, projectId, fixture, fixturePage, fixturePages]);

  const groups = useMemo(() => {
    const q = query.trim().toLowerCase();
    const out = new Map<string, WikiPage[]>();
    for (const p of wiki?.pages ?? []) {
      if (q && !`${p.title} ${p.summary} ${p.path}`.toLowerCase().includes(q)) continue;
      out.set(p.category, [...(out.get(p.category) ?? []), p]);
    }
    return [...out.entries()];
  }, [wiki, query]);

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

  const save = async () => {
    if (!path) return;
    try {
      if (fixture) setEdits((m) => ({ ...m, [path]: draft }));
      else await api.saveWikiPage(projectId, path, draft);
      setText(draft);
      setEditing(false);
      reload();
    } catch (e) {
      setError(String(e));
    }
  };

  const remove = async () => {
    if (!path || !wiki) return;
    try {
      if (!fixture) await api.deleteWikiPage(projectId, path);
      else setWiki({ ...wiki, pages: wiki.pages.filter((p) => p.path !== path) });
      setPath("index.md");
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

  /** Links between pages open here instead of leaving the app's page. */
  const onReaderClick = (e: React.MouseEvent) => {
    const a = (e.target as Element).closest?.("a[href]");
    if (!a || !path) return;
    const href = a.getAttribute("href") ?? "";
    if (externalHref(href)) return;
    const to = wikiLink(path, href);
    if (href.startsWith("#") && !to) return;
    e.preventDefault();
    if (to) setPath(to);
  };

  if (!wiki) return null;

  if (!wiki.enabled) {
    return (
      <Box component="section" aria-label="Wiki" sx={{ ...CARD_SX, p: 4, display: "flex", gap: 4, alignItems: "center" }}>
        <Vignette kind="tree" sx={{ width: 200, flexShrink: 0, display: { xs: "none", sm: "block" } }} />
        <Box>
          <Typography component="h2" sx={{ ...CARD_TITLE_SX, fontSize: 20, mb: 0.75 }}>
            Wiki
          </Typography>
          <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, lineHeight: 1.55, maxWidth: 560 }}>
            Give the project a memory that grows. The model reads the wiki before it works and files what it learns into short
            Markdown pages: how things work, what was decided and why. A small model pays for an index and a few pages instead of
            rereading everything. You can add documents for it to digest.
          </Typography>
          <Button variant="contained" disableElevation onClick={() => void toggle(true)}>
            Start a wiki
          </Button>
          {error && (
            <Typography role="alert" sx={{ mt: 1, fontSize: 13, color: "var(--oh-red)" }}>
              {error}
            </Typography>
          )}
        </Box>
      </Box>
    );
  }

  const current = wiki.pages.find((p) => p.path === path);
  const editable = !!path && !path.startsWith("sources/") && path !== "index.md" && path !== "log.md";
  const navItem = (key: string, label: React.ReactNode, to: string, extra?: React.ReactNode, role?: string) => (
    <Box
      key={key}
      role={role}
      component="button"
      type="button"
      aria-current={path === to ? "page" : undefined}
      onClick={() => setPath(to)}
      sx={{
        display: "block",
        width: "100%",
        textAlign: "left",
        border: 0,
        bgcolor: path === to ? "var(--oh-accent-soft)" : "transparent",
        color: path === to ? "var(--oh-label)" : "inherit",
        font: "inherit",
        cursor: "pointer",
        px: 1,
        py: 0.6,
        borderRadius: "8px",
        "&:hover": { bgcolor: path === to ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      <Typography component="span" sx={{ display: "block", fontSize: 14.5, fontWeight: 550, lineHeight: 1.3 }}>
        {label}
      </Typography>
      {extra}
    </Box>
  );

  return (
    <Box component="section" aria-label="Wiki" sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", md: "260px minmax(0, 1fr)" }, gap: 3, alignItems: "start" }}>
      {/* Pages */}
      <Box component="nav" aria-label="Wiki contents" sx={{ position: { md: "sticky" }, top: 0, display: "flex", flexDirection: "column", gap: 1.5 }}>
        <Box sx={{ display: "flex", alignItems: "baseline", justifyContent: "space-between" }}>
          <Typography component="h2" sx={CARD_TITLE_SX}>
            Wiki · {wiki.pages.length} {wiki.pages.length === 1 ? "page" : "pages"}
          </Typography>
        </Box>
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, px: 1, height: 34, borderRadius: "10px", bgcolor: "var(--oh-fill)" }}>
          <SearchIcon aria-hidden sx={{ fontSize: 18, color: "var(--oh-label-3)" }} />
          <InputBase value={query} onChange={(e) => setQuery(e.target.value)} placeholder="Find a page" inputProps={{ "aria-label": "Find a page" }} sx={{ flex: 1, fontSize: 14 }} />
        </Box>

        <Box>
          {navItem("index", <Box component="span" sx={{ display: "inline-flex", alignItems: "center", gap: 0.75 }}><ListIcon sx={{ fontSize: 16, color: "var(--oh-label-3)" }} />Index</Box>, "index.md")}
        </Box>

        {wiki.pages.length === 0 ? (
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", px: 1, lineHeight: 1.45 }}>
            No pages yet. Start a chat in the project, or add sources and ingest them.
          </Typography>
        ) : (
          <Box role="list" aria-label="Wiki pages" sx={{ display: "flex", flexDirection: "column", gap: 1.25 }}>
            {groups.length === 0 && <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)", px: 1 }}>No page matches.</Typography>}
            {groups.map(([category, pages]) => (
              <Box key={category}>
                <Typography sx={{ ...GROUP_SX, px: 1, mb: 0.25 }}>{category}</Typography>
                {pages.map((p) =>
                  navItem(
                    p.path,
                    p.title,
                    p.path,
                    p.summary ? (
                      <Typography component="span" sx={{ display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden", fontSize: 12.5, color: "var(--oh-label-2)", lineHeight: 1.35, mt: 0.15 }}>
                        {p.summary}
                      </Typography>
                    ) : null,
                    "listitem",
                  ),
                )}
              </Box>
            ))}
          </Box>
        )}

        {wiki.sources.length > 0 && (
          <Box>
            <Typography sx={{ ...GROUP_SX, px: 1, mb: 0.5 }}>Source files</Typography>
            <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap", px: 0.5 }}>
              {wiki.sources.map((s) => (
                <Chip key={s} size="small" variant={path === s ? "filled" : "outlined"} label={s.replace("sources/", "")} onClick={() => setPath(s)} sx={mono} />
              ))}
            </Box>
          </Box>
        )}

        <Box sx={{ display: "flex", flexDirection: "column", alignItems: "flex-start", gap: 0.25, "& .MuiButton-root": { minWidth: 0, px: 1 } }}>
          <Button size="small" onClick={() => fileInput.current?.click()}>
            Add sources…
          </Button>
          <Button size="small" disabled={!onStartChat || wiki.pages.length === 0} onClick={() => onStartChat?.(LINT_PROMPT)}>
            Check the wiki
          </Button>
          <Button size="small" onClick={() => setPath("SCHEMA.md")}>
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
          <Button size="small" color="inherit" onClick={() => void toggle(false)} sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>
            Turn off the wiki (keeps its pages)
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
      </Box>

      {/* The open page */}
      <Box sx={{ minWidth: 0, display: "flex", flexDirection: "column", gap: 1.5 }}>
        {added.length > 0 && (
          <Box sx={{ ...CARD_SX, display: "flex", alignItems: "center", gap: 1.5, p: 1.5 }}>
            <Typography sx={{ flex: 1, fontSize: 14 }}>
              Added {added.length === 1 ? added[0] : `${added.length} sources`}. Ingesting reads {added.length === 1 ? "it" : "them"} and files
              what matters into pages.
            </Typography>
            <Button
              size="small"
              variant="contained"
              disableElevation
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
        {error && (
          <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red)" }}>
            {error}
          </Typography>
        )}

        <Box component="article" aria-label={current?.title ?? path ?? "Wiki page"} sx={{ ...CARD_SX, p: { xs: 2.5, md: 4 }, minHeight: 420 }}>
          <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 2.5 }}>
            <ArticleIcon aria-hidden sx={{ fontSize: 16, color: "var(--oh-accent)" }} />
            <Typography sx={{ ...EYEBROW_SX, fontSize: 11.5 }}>{current?.category ?? (path === "index.md" ? "Index" : path === "SCHEMA.md" ? "Rules" : path?.startsWith("sources/") ? "Source" : "Page")}</Typography>
            <Typography noWrap sx={{ ...mono, fontSize: 12, color: "var(--oh-label-3)", flex: 1, minWidth: 0 }}>
              {path}
            </Typography>
            {editable && !editing && (
              <Button size="small" startIcon={<EditIcon />} disabled={text === null} onClick={() => setEditing(true)}>
                Edit
              </Button>
            )}
            {editing && (
              <>
                {path?.startsWith("pages/") && (
                  <Button size="small" color="error" onClick={() => void remove()}>
                    Delete page
                  </Button>
                )}
                <Button
                  size="small"
                  onClick={() => {
                    setDraft(text ?? "");
                    setEditing(false);
                  }}
                >
                  Cancel
                </Button>
                <Button size="small" variant="contained" disableElevation onClick={() => void save()}>
                  Save
                </Button>
              </>
            )}
          </Box>

          {text === null ? (
            <Typography sx={{ fontSize: 14, color: "var(--oh-label-3)" }}>Opening…</Typography>
          ) : editing ? (
            <InputBase
              multiline
              fullWidth
              minRows={16}
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              inputProps={{ "aria-label": "Page text", spellCheck: false }}
              sx={{ ...mono, fontSize: 14, lineHeight: 1.6, alignItems: "flex-start", p: 1.5, borderRadius: "10px", bgcolor: "var(--oh-fill)" }}
            />
          ) : path?.startsWith("sources/") && !path.endsWith(".md") ? (
            <Box component="pre" className="selectable" sx={{ ...mono, whiteSpace: "pre-wrap", m: 0 }}>
              {text}
            </Box>
          ) : (
            <Box ref={reader} onClick={onReaderClick} sx={{ maxWidth: 720, "& h1": { fontSize: 28, letterSpacing: "-0.01em", mt: 0 } }}>
              <MarkdownText text={text} />
            </Box>
          )}
        </Box>

        {wiki.log.length > 0 && (
          <Box aria-label="Recent wiki changes" sx={{ px: 0.5 }}>
            <Typography sx={{ ...GROUP_SX, mb: 0.5 }}>Recent changes</Typography>
            {wiki.log.slice(0, 5).map((l, i) => (
              <Typography key={i} noWrap sx={{ ...mono, fontSize: 12, color: "var(--oh-label-2)", lineHeight: 1.7 }} title={l}>
                {l}
              </Typography>
            ))}
          </Box>
        )}
      </Box>
    </Box>
  );
}

/**
 * The wiki on the project's front page: a few pages to jump into, and a way
 * to open the whole thing.
 */
export function WikiGlance({
  projectId,
  fixture,
  wiki: given,
  wikiError,
  onWiki,
  onOpen,
}: {
  projectId: string;
  fixture?: WikiInfo;
  /** When the parent already loaded the wiki, skip a second get_wiki. */
  wiki?: WikiInfo | null;
  wikiError?: string | null;
  onWiki?: (wiki: WikiInfo) => void;
  onOpen: (path?: string) => void;
}) {
  const owned = given !== undefined;
  const local = useWiki(projectId, fixture, !owned);
  const wiki = owned ? given : local.wiki;
  const [ownedError, setOwnedError] = useState<string | null>(null);
  const error = owned ? (ownedError ?? wikiError ?? null) : local.error;
  const setWiki = (next: WikiInfo) => {
    if (onWiki) onWiki(next);
    else local.setWiki(next);
  };
  const setError = owned ? setOwnedError : local.setError;
  if (!wiki) return null;
  const pages = wiki.pages.filter((p) => p.path !== "pages/brief.md");
  return (
    <Box component="section" aria-label="Wiki at a glance" sx={CARD_SX}>
      <Box sx={{ display: "flex", alignItems: "center", mb: 0.75 }}>
        <Typography component="h2" sx={{ ...CARD_TITLE_SX, flex: 1 }}>
          Wiki{wiki.enabled ? ` · ${pages.length} ${pages.length === 1 ? "page" : "pages"}` : ""}
        </Typography>
        {wiki.enabled && (
          <Button size="small" endIcon={<ArrowIcon />} onClick={() => onOpen()}>
            Open
          </Button>
        )}
      </Box>
      {!wiki.enabled ? (
        <>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>
            A memory that grows: chats file what they learn into short pages and read them before they work.
          </Typography>
          <Button
            size="small"
            variant="outlined"
            onClick={() => {
              if (fixture) setWiki({ ...wiki, enabled: true });
              else api.setWikiEnabled(projectId, true).then(setWiki).catch((e: unknown) => setError(String(e)));
            }}
          >
            Start a wiki
          </Button>
        </>
      ) : pages.length === 0 ? (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45 }}>No pages yet. Chats in the project add them as they learn.</Typography>
      ) : (
        <Box sx={{ display: "flex", flexDirection: "column", mx: -0.75 }}>
          {pages.slice(0, 5).map((p) => (
            <Box
              key={p.path}
              component="button"
              type="button"
              onClick={() => onOpen(p.path)}
              sx={{ textAlign: "left", border: 0, bgcolor: "transparent", color: "inherit", font: "inherit", cursor: "pointer", px: 0.75, py: 0.5, borderRadius: "8px", "&:hover": { bgcolor: "var(--oh-fill)" }, "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } }}
            >
              <Typography component="span" sx={{ display: "block", fontSize: 14, fontWeight: 550, lineHeight: 1.3 }}>
                {p.title}
              </Typography>
              {p.summary && (
                <Typography component="span" noWrap sx={{ display: "block", fontSize: 12.5, color: "var(--oh-label-2)" }}>
                  {p.summary}
                </Typography>
              )}
            </Box>
          ))}
          {pages.length > 5 && (
            <Button size="small" onClick={() => onOpen()} sx={{ alignSelf: "flex-start", ml: 0.25 }}>
              {pages.length - 5} more
            </Button>
          )}
        </Box>
      )}
      {error && (
        <Typography role="alert" sx={{ mt: 1, fontSize: 13, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
