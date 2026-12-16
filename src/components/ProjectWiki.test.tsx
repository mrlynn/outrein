import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { WIKI, WIKI_PAGE } from "../wiki/fixture";

afterEach(() => cleanup());

const setWikiEnabled = vi.fn(() => Promise.resolve({ ...WIKI, pages: [], log: [], sources: [] }));
const readWikiPage = vi.fn(() => Promise.resolve(WIKI_PAGE));
const saveWikiPage = vi.fn(() => Promise.resolve());
const addWikiSources = vi.fn(() => Promise.resolve(["sources/notes.md"]));
const getWiki = vi.fn(() => Promise.resolve(WIKI));
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      getWiki: (...a: unknown[]) => getWiki(...(a as [])),
      setWikiEnabled: (...a: unknown[]) => setWikiEnabled(...(a as [])),
      readWikiPage: (...a: unknown[]) => readWikiPage(...(a as [])),
      saveWikiPage: (...a: unknown[]) => saveWikiPage(...(a as [])),
      addWikiSources: (...a: unknown[]) => addWikiSources(...(a as [])),
    },
  };
});

const { ProjectWiki, LINT_PROMPT, ingestPrompt, wikiLink } = await import("./ProjectWiki");

describe("wikiLink", () => {
  it("resolves links between pages and leaves other links alone", () => {
    expect(wikiLink("pages/components/levels.md", "game-loop.md")).toBe("pages/components/game-loop.md");
    expect(wikiLink("pages/components/levels.md", "../decisions/scoring.md")).toBe("pages/decisions/scoring.md");
    expect(wikiLink("index.md", "pages/overview.md")).toBe("pages/overview.md");
    expect(wikiLink("index.md", "https://example.com/a.md")).toBeNull();
    expect(wikiLink("index.md", "#top")).toBeNull();
  });
});

describe("Project wiki", () => {
  it("starts a wiki for a project", async () => {
    getWiki.mockImplementationOnce(() => Promise.resolve({ ...WIKI, enabled: false }));
    const user = userEvent.setup();
    render(<ProjectWiki projectId="p1" />);
    await user.click(await screen.findByRole("button", { name: "Start a wiki" }));
    expect(setWikiEnabled).toHaveBeenCalledWith("p1", true);
    expect(await screen.findByText("Wiki · 0 pages")).toBeTruthy();
  });

  it("lists pages by category, opens and edits one, and checks the wiki", async () => {
    const onStartChat = vi.fn();
    const user = userEvent.setup();
    render(<ProjectWiki projectId="p1" onStartChat={onStartChat} />);
    const list = await screen.findByRole("list", { name: "Wiki pages" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(5);
    expect(within(list).getByText("Decisions")).toBeTruthy();

    await user.click(within(list).getByText("Levels"));
    expect(readWikiPage).toHaveBeenCalledWith("p1", "pages/components/levels.md");
    expect(await screen.findByText(/Brick colours come from the row/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Edit" }));
    await user.type(screen.getByLabelText("Page text"), " Extra.");
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(saveWikiPage).toHaveBeenCalledWith("p1", "pages/components/levels.md", `${WIKI_PAGE} Extra.`);

    // A link between pages opens the other page here.
    await user.click(await screen.findByRole("link", { name: "Scoring" }));
    expect(readWikiPage).toHaveBeenLastCalledWith("p1", "pages/decisions/scoring.md");

    await user.click(await screen.findByRole("button", { name: "Check the wiki" }, { timeout: 3000 }));
    expect(onStartChat).toHaveBeenCalledWith(LINT_PROMPT);
  });

  it("adds sources and offers to ingest them in a new chat", async () => {
    const onStartChat = vi.fn();
    const user = userEvent.setup();
    const readFile = vi.fn((name: string) => Promise.resolve({ name, kind: "text", size: 5, text: "notes", pages: null, truncated: false }));
    render(<ProjectWiki projectId="p1" onStartChat={onStartChat} readFile={readFile} />);
    await screen.findByRole("list", { name: "Wiki pages" });
    await user.upload(screen.getByLabelText("Add sources"), new File(["notes"], "notes.txt", { type: "text/plain" }));
    // Reading the file and saving the source are async after the upload event.
    await waitFor(() => expect(addWikiSources).toHaveBeenCalled());
    await user.click(await screen.findByRole("button", { name: "Ingest in a new chat" }));
    expect(onStartChat).toHaveBeenCalledWith(ingestPrompt(["sources/notes.md"]));
    expect(ingestPrompt(["sources/notes.md"])).toContain("`sources/notes.md`");
  });
});
