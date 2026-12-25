import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { LIBRARY_OPEN_KEY, Sidebar, type Section } from "./Sidebar";
import { StaticFeatures } from "../features";
import { activity } from "../ui/activity";
import { RUNNING_JOBS } from "../ui/activityFixture";

const status = { modelCount: 2, reachable: ["Ollama"], unreachable: [], loading: false };

function renderSidebar(section: Section, onSection = vi.fn(), lab = true, onNewChat = vi.fn()) {
  const searchRef = { current: null };
  render(
    <StaticFeatures lab={lab}>
    <Sidebar
      conversations={[]}
      selectedId={null}
      search=""
      onSearch={() => {}}
      searchRef={searchRef}
      onSelect={() => {}}
      onNewChat={onNewChat}
      onDelete={() => {}}
      onRename={() => {}}
      onOpenSettings={() => {}}
      onLearn={() => {}}
      status={status}
      section={section}
      onSection={onSection}
    />
    </StaticFeatures>,
  );
  return onSection;
}

describe("Sidebar", () => {
  beforeEach(() => {
    localStorage.removeItem(LIBRARY_OPEN_KEY);
    localStorage.removeItem("outrein.labKeptOpen");
  });

  it("renders one brand image above New chat", () => {
    renderSidebar("chat");
    const bird = document.querySelector(".pip-brand > .pip")!;
    expect(bird.parentElement?.childElementCount).toBe(1);
    expect(bird.classList.contains("engraved-idle")).toBe(true);
  });

  it("activates a Lab section with Space and does not nest the Lab nav", async () => {
    const user = userEvent.setup();
    const onSection = renderSidebar("test");
    const lab = screen.getByRole("navigation", { name: "Lab" });
    expect(lab.parentElement?.closest("nav")).toBeNull();
    screen.getByRole("button", { name: "Compare" }).focus();
    await user.keyboard(" ");
    expect(onSection).toHaveBeenCalledWith("compare");
  });

  it("keeps Chats as a sibling landmark, not a wrapper around Lab", () => {
    renderSidebar("chat");
    const lab = screen.getByRole("navigation", { name: "Lab" });
    const chats = screen.getByRole("navigation", { name: "Chats" });
    expect(lab.contains(chats)).toBe(false);
    expect(chats.contains(lab)).toBe(false);
  });

  it("hides the Lab sections when Lab and learning is off", () => {
    renderSidebar("chat", vi.fn(), false);
    expect(screen.queryByRole("navigation", { name: "Lab" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Compare" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Lessons" })).toBeNull();
    expect(screen.getByRole("button", { name: "Library" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Models" })).toBeNull();
    expect(screen.getByRole("navigation", { name: "Chats" })).toBeTruthy();
  });

  it("names the connected model server and opens model settings from it", async () => {
    const user = userEvent.setup();
    const onOpenModels = vi.fn();
    render(
      <Sidebar
        conversations={[]}
        selectedId={null}
        search=""
        onSearch={() => {}}
        onSelect={() => {}}
        onDelete={() => {}}
        onRename={() => {}}
        onOpenSettings={() => {}}
        onOpenModels={onOpenModels}
        status={status}
        section="chat"
        onSection={() => {}}
      />,
    );
    await user.click(screen.getByRole("button", { name: /Ollama connected/ }));
    expect(onOpenModels).toHaveBeenCalled();
  });

  it("says what is running on the status line, and opens the list from it", async () => {
    const user = userEvent.setup();
    const onOpenRunning = vi.fn();
    const onOpenModels = vi.fn();
    const at = (modelCount: number) => (
      <Sidebar
        conversations={[]}
        selectedId={null}
        search=""
        onSearch={() => {}}
        onSelect={() => {}}
        onDelete={() => {}}
        onRename={() => {}}
        onOpenSettings={() => {}}
        onOpenModels={onOpenModels}
        onOpenRunning={onOpenRunning}
        status={{ ...status, modelCount }}
        section="chat"
        onSection={() => {}}
      />
    );
    const { rerender } = render(at(2));
    act(() => activity.set({ jobs: RUNNING_JOBS.filter((j) => j.state !== "waiting"), loaded: [] }));
    await user.click(screen.getByRole("button", { name: /^\d+ running/ }));
    act(() => activity.set({ jobs: [], loaded: [] }));
    await user.click(screen.getByRole("button", { name: /^Ollama connected/ }));
    expect(onOpenRunning).toHaveBeenCalledTimes(2);
    // Without a model the line still leads to where that is fixed.
    rerender(at(0));
    await user.click(screen.getByRole("button", { name: /no models/ }));
    expect(onOpenModels).toHaveBeenCalledTimes(1);
  });

  it("opens and closes Model Lab", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("outrein.labKeptOpen");
    renderSidebar("chat");
    const toggle = screen.getByRole("button", { name: "Model Lab" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("button", { name: "Compare" })).toBeNull();
    await user.click(toggle);
    expect(screen.getByRole("button", { name: "Compare" })).toBeTruthy();
  });

  it("folds Model Lab away after leaving a Lab screen, unless it was opened by hand", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("outrein.labKeptOpen");
    const at = (section: Section) => (
      <StaticFeatures lab>
        <Sidebar
          conversations={[]}
          selectedId={null}
          search=""
          onSearch={() => {}}
          onSelect={() => {}}
          onDelete={() => {}}
          onRename={() => {}}
          onOpenSettings={() => {}}
          status={status}
          section={section}
          onSection={() => {}}
        />
      </StaticFeatures>
    );
    const { rerender } = render(at("compare"));
    expect(screen.getByRole("button", { name: "Compare" })).toBeTruthy();
    rerender(at("chat"));
    expect(screen.queryByRole("button", { name: "Compare" })).toBeNull();
    // Opened by hand, it stays through a visit.
    await user.click(screen.getByRole("button", { name: "Model Lab" }));
    rerender(at("compare"));
    rerender(at("chat"));
    expect(screen.getByRole("button", { name: "Compare" })).toBeTruthy();
    // Folded by hand on a Lab screen, it stays folded.
    rerender(at("compare"));
    await user.click(screen.getByRole("button", { name: "Model Lab" }));
    expect(screen.queryByRole("button", { name: "Compare" })).toBeNull();
    rerender(at("chat"));
    expect(screen.queryByRole("button", { name: "Compare" })).toBeNull();
  });

  it("lists the five projects used last and the open one, and folds the rest", async () => {
    const user = userEvent.setup();
    const projects = ["A", "B", "C", "D", "E", "F", "G"].map((name, i) => ({
      id: name,
      name: `Project ${name}`,
      instructions: "",
      goal: "",
      starters: [],
      workspace: null,
      model: null,
      files: [],
      createdAt: "2026-01-01T00:00:00Z",
      updatedAt: `2026-01-0${i + 1}T00:00:00Z`,
    }));
    render(
      <Sidebar
        conversations={[]}
        selectedId={null}
        search=""
        onSearch={() => {}}
        onSelect={() => {}}
        onDelete={() => {}}
        onRename={() => {}}
        onOpenSettings={() => {}}
        status={status}
        section="chat"
        onSection={() => {}}
        projects={projects}
        activeProjectId="A"
        onOpenProject={() => {}}
      />,
    );
    const names = () => screen.getAllByRole("button", { name: /^Project / }).map((b) => b.textContent);
    expect(names()).toEqual(["Project A", "Project D", "Project E", "Project F", "Project G"]);
    await user.click(screen.getByRole("button", { name: "2 more" }));
    expect(names()).toHaveLength(7);
    await user.click(screen.getByRole("button", { name: "Show fewer" }));
    expect(names()).toHaveLength(5);
  });

  it("starts a new chat from the button", async () => {
    const user = userEvent.setup();
    const onNewChat = vi.fn();
    renderSidebar("chat", vi.fn(), false, onNewChat);
    await user.click(screen.getByRole("button", { name: "New chat" }));
    expect(onNewChat).toHaveBeenCalled();
  });

  it("keeps Library collapsed by default, with Recipes and Models out of sight", () => {
    renderSidebar("chat", vi.fn(), false);
    const library = screen.getByRole("button", { name: "Library" });
    expect(library.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("button", { name: "Recipes" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Models" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Activity" })).toBeNull();
  });

  it("opens and closes Library, and remembers the choice", async () => {
    const user = userEvent.setup();
    const { unmount } = render(
      <StaticFeatures lab={false}>
        <Sidebar
          conversations={[]}
          selectedId={null}
          search=""
          onSearch={() => {}}
          onSelect={() => {}}
          onDelete={() => {}}
          onRename={() => {}}
          onOpenSettings={() => {}}
          onOpenMemory={() => {}}
          onOpenConnect={() => {}}
          status={status}
          section="chat"
          onSection={() => {}}
        />
      </StaticFeatures>,
    );
    const library = screen.getByRole("button", { name: "Library" });
    await user.click(library);
    expect(library.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("button", { name: "Recipes" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Models" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Activity" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Memory" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Connect apps" })).toBeTruthy();
    expect(localStorage.getItem(LIBRARY_OPEN_KEY)).toBe("1");
    unmount();
    renderSidebar("chat", vi.fn(), false);
    expect(screen.getByRole("button", { name: "Library" }).getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("button", { name: "Recipes" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Library" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Recipes" })).toBeNull());
    expect(localStorage.getItem(LIBRARY_OPEN_KEY)).toBe("0");
  });

  it("opens Library with the Right arrow and closes it with Left", async () => {
    const user = userEvent.setup();
    renderSidebar("chat", vi.fn(), false);
    const library = screen.getByRole("button", { name: "Library" });
    library.focus();
    await user.keyboard("{ArrowRight}");
    expect(library.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("button", { name: "Recipes" })).toBeTruthy();
    library.focus();
    await user.keyboard("{ArrowLeft}");
    expect(screen.getByRole("button", { name: "Library" }).getAttribute("aria-expanded")).toBe("false");
    await waitFor(() => expect(screen.queryByRole("button", { name: "Recipes" })).toBeNull());
  });

  it("shows Library expanded on a Library screen, and marks the parent when it is folded", async () => {
    const user = userEvent.setup();
    const at = (section: Section) => (
      <StaticFeatures lab={false}>
        <Sidebar
          conversations={[]}
          selectedId={null}
          search=""
          onSearch={() => {}}
          onSelect={() => {}}
          onDelete={() => {}}
          onRename={() => {}}
          onOpenSettings={() => {}}
          status={status}
          section={section}
          onSection={() => {}}
        />
      </StaticFeatures>
    );
    const { rerender } = render(at("recipes"));
    expect(screen.getByRole("button", { name: "Library" }).getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByRole("button", { name: "Recipes" }).getAttribute("aria-current")).toBe("page");
    await user.click(screen.getByRole("button", { name: "Library" }));
    const folded = screen.getByRole("button", { name: "Library" });
    expect(folded.getAttribute("aria-expanded")).toBe("false");
    expect(folded.getAttribute("aria-current")).toBe("page");
    rerender(at("chat"));
    expect(screen.getByRole("button", { name: "Library" }).getAttribute("aria-expanded")).toBe("false");
    expect(screen.getByRole("button", { name: "Library" }).getAttribute("aria-current")).toBeNull();
  });

  it("puts a child's attention dot on the collapsed Library row", async () => {
    const user = userEvent.setup();
    render(
      <StaticFeatures lab={false}>
        <Sidebar
          conversations={[]}
          selectedId={null}
          search=""
          onSearch={() => {}}
          onSelect={() => {}}
          onDelete={() => {}}
          onRename={() => {}}
          onOpenSettings={() => {}}
          status={status}
          section="chat"
          onSection={() => {}}
          activityBadge={4}
        />
      </StaticFeatures>,
    );
    expect(screen.getByRole("button", { name: "Library, something needs attention" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Activity, 4 to look at" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Library, something needs attention" }));
    expect(screen.getByRole("button", { name: "Library" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Activity, 4 to look at" })).toBeTruthy();
  });

  it("shows Update ready in the footer without hiding the server status", async () => {
    const user = userEvent.setup();
    const onOpenUpdate = vi.fn();
    render(
      <StaticFeatures lab>
        <Sidebar
          conversations={[]}
          selectedId={null}
          search=""
          onSearch={() => {}}
          searchRef={{ current: null }}
          onSelect={() => {}}
          onNewChat={() => {}}
          onDelete={() => {}}
          onRename={() => {}}
          onOpenSettings={() => {}}
          onLearn={() => {}}
          status={status}
          section="chat"
          onSection={() => {}}
          updateLabel="Update ready"
          onOpenUpdate={onOpenUpdate}
        />
      </StaticFeatures>,
    );
    expect(screen.getByText(/Ollama/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Update ready" }));
    expect(onOpenUpdate).toHaveBeenCalledOnce();
  });

  it("exports a chat as Markdown from its context menu", async () => {
    const user = userEvent.setup();
    const onExport = vi.fn();
    const now = new Date().toISOString();
    render(
      <Sidebar
        conversations={[
          {
            id: "c1",
            title: "Fix the parser",
            model: "ollama::qwen3:8b",
            workspace: null,
            profileId: null,
            compareGroup: null,
            reviewEdits: null,
            planFirst: null,
            createdAt: now,
            updatedAt: now,
          },
        ]}
        selectedId="c1"
        search=""
        onSearch={() => {}}
        searchRef={{ current: null }}
        onSelect={() => {}}
        onDelete={() => {}}
        onRename={() => {}}
        onExport={onExport}
        onOpenSettings={() => {}}
        status={status}
        section="chat"
        onSection={() => {}}
      />,
    );
    await user.pointer({ keys: "[MouseRight]", target: screen.getByText("Fix the parser") });
    await user.click(screen.getByRole("menuitem", { name: "Export as Markdown…" }));
    expect(onExport).toHaveBeenCalledWith("c1");
  });
});
