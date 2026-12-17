import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Sidebar } from "./Sidebar";
import { ProjectView, draftOf } from "./ProjectView";
import { DeleteProjectDialog } from "./DeleteProjectDialog";
import { NewProjectDialog, folderName } from "./NewProjectDialog";
import { StaticFeatures } from "../features";
import { runState } from "../runState";
import type { Attachment, Conversation, ModelEntry, Project, Thread } from "../api";

const status = { modelCount: 1, reachable: ["Ollama"], unreachable: [], loading: false };

function chat(id: string, title: string, projectId: string | null = null): Conversation {
  return {
    id,
    title,
    model: "ollama::qwen3:8b",
    workspace: null,
    profileId: null,
    compareGroup: null,
    reviewEdits: null,
    planFirst: null,
    projectId,
    pinnedAt: null,
    archivedAt: null,
    createdAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
  } as Conversation;
}

const garden: Project = {
  id: "p1",
  name: "Garden",
  instructions: "Answer in metric units.",
  workspace: null,
  model: null,
  files: [],
  goal: "",
  starters: [],
  createdAt: "",
  updatedAt: "",
};

const model: ModelEntry = {
  key: "ollama::qwen3:8b",
  name: "qwen3:8b",
  backendId: "ollama",
  backendName: "Ollama",
  size: 0,
  parameterSize: "8B",
  quantization: null,
  loaded: false,
  sizeVram: null,
  expiresAt: null,
  fit: null,
  family: null,
};

function sidebar(props: Partial<React.ComponentProps<typeof Sidebar>> = {}) {
  const handlers = { onOpenProject: vi.fn(), onNewProject: vi.fn(), onMoveToProject: vi.fn(), onSelect: vi.fn() };
  render(
    <StaticFeatures lab={false}>
      <Sidebar
        conversations={[chat("c1", "Bed layout", "p1"), chat("c2", "Tax question")]}
        selectedId={null}
        search=""
        onSearch={() => {}}
        onDelete={() => {}}
        onRename={() => {}}
        onOpenSettings={() => {}}
        status={status}
        section="chat"
        onSection={() => {}}
        projects={[garden]}
        {...handlers}
        {...props}
      />
    </StaticFeatures>,
  );
  return handlers;
}

describe("Projects in the sidebar", () => {
  it("lists projects with their chat counts and keeps project chats out of the main list", async () => {
    const h = sidebar();
    const nav = screen.getByRole("navigation", { name: "Projects" });
    const row = within(nav).getByRole("button", { name: /Garden/ });
    expect(row.textContent).toContain("1");
    const chats = screen.getByRole("navigation", { name: "Chats" });
    expect(within(chats).queryByText("Bed layout")).toBeNull();
    expect(within(chats).getByText("Tax question")).toBeTruthy();
    await userEvent.click(row);
    expect(h.onOpenProject).toHaveBeenCalledWith("p1");
    await userEvent.click(within(nav).getByRole("button", { name: "New project" }));
    expect(h.onNewProject).toHaveBeenCalled();
  });

  it("finds project chats when searching", () => {
    sidebar({ search: "bed", searchMessages: async () => [] });
    expect(screen.getByText("Bed layout")).toBeTruthy();
    expect(screen.queryByRole("navigation", { name: "Projects" })).toBeNull();
  });

  it("moves a chat into a project from its menu", async () => {
    const h = sidebar();
    fireEvent.contextMenu(screen.getByText("Tax question"));
    await userEvent.click(screen.getByRole("menuitem", { name: "Move to Garden" }));
    expect(h.onMoveToProject).toHaveBeenCalledWith("c2", "p1");
  });

  it("marks the project of the open chat", () => {
    sidebar({ selectedId: "c1" });
    expect(within(screen.getByRole("navigation", { name: "Projects" })).getByRole("button", { name: /Garden/ }).getAttribute("aria-current")).toBe("page");
  });
});

describe("Project page", () => {
  function page(project: Project = garden, extra: Partial<React.ComponentProps<typeof ProjectView>> = {}) {
    const h = {
      onSave: vi.fn(async () => {}),
      onDelete: vi.fn(),
      onNewChat: vi.fn(),
      onOpenChat: vi.fn(),
      onChooseFolder: vi.fn(async () => "/Users/me/garden"),
    };
    render(<ProjectView project={project} chats={[chat("c1", "Bed layout", "p1")]} models={[model]} briefFixture="" libraryFixture={[]} usageFixture={{ chats: [], models: [], days: [] }} {...h} {...extra} />);
    return h;
  }

  it("saves instructions on blur, and starts and opens chats", async () => {
    const user = userEvent.setup();
    const h = page();
    await user.click(screen.getByRole("tab", { name: "Settings" }));
    const box = screen.getByRole("textbox", { name: "Project instructions" });
    await user.clear(box);
    await user.type(box, "Use metric.");
    await user.tab();
    expect(h.onSave).toHaveBeenCalledWith({ ...draftOf(garden), instructions: "Use metric." });
    await user.click(screen.getByRole("tab", { name: "Overview" }));
    await user.click(screen.getByRole("button", { name: "New chat in Garden" }));
    expect(h.onNewChat).toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: /Bed layout/ }));
    expect(h.onOpenChat).toHaveBeenCalledWith("c1");
  });

  it("picks a folder and adds files", async () => {
    const user = userEvent.setup();
    const file: Attachment = { name: "beds.md", kind: "text", size: 20, text: "Three raised beds", truncated: false };
    const readFile = vi.fn(async () => file);
    const h = page(garden, { readFile });
    await user.click(screen.getByRole("tab", { name: "Settings" }));
    await user.click(screen.getByRole("button", { name: "Choose…" }));
    await user.click(screen.getByRole("tab", { name: "Library" }));
    await waitFor(() => expect(h.onSave).toHaveBeenCalledWith({ ...draftOf(garden), workspace: "/Users/me/garden" }));
    const input = document.querySelector('input[type="file"]') as HTMLInputElement;
    await user.upload(input, new File(["Three raised beds"], "beds.md", { type: "text/markdown" }));
    await waitFor(() => expect(h.onSave).toHaveBeenLastCalledWith({ ...draftOf(garden), files: [file] }));
  });

  it("unpins a file so chats search it instead of getting it whole", async () => {
    const user = userEvent.setup();
    const file: Attachment = { name: "spec.pdf", kind: "pdf", size: 900, text: "Long spec", truncated: false };
    const h = page({ ...garden, files: [file] }, { initialTab: "library" });
    await user.click(screen.getByRole("button", { name: "Unpin spec.pdf" }));
    expect(h.onSave).toHaveBeenLastCalledWith({ ...draftOf(garden), files: [{ ...file, unpinned: true }] });
  });

  it("shows save errors and asks to delete from the actions menu", async () => {
    const user = userEvent.setup();
    const h = page(garden, { onSave: vi.fn(async () => Promise.reject(new Error("A project needs a name."))) });
    const name = screen.getByRole("textbox", { name: "Project name" });
    await user.clear(name);
    await user.type(name, "Yard{Enter}");
    expect((await screen.findByRole("alert")).textContent).toContain("A project needs a name.");
    await user.click(screen.getByRole("button", { name: "Project actions" }));
    await user.click(screen.getByRole("menuitem", { name: "Delete Project…" }));
    expect(h.onDelete).toHaveBeenCalled();
  });
  it("says which chats are still working and which have a new reply", () => {
    runState.reset();
    act(() => runState.start("c1"));
    render(
      <ProjectView
        project={garden}
        chats={[chat("c1", "Bed layout", "p1"), chat("c2", "Watering", "p1")]}
        models={[model]}
        onSave={vi.fn(async () => {})}
        onDelete={vi.fn()}
        onNewChat={vi.fn()}
        onOpenChat={vi.fn()}
        onChooseFolder={vi.fn(async () => null)}
      />,
    );
    expect(screen.getByRole("button", { name: /Bed layout/ }).textContent).toContain("Working…");
    expect(screen.getByRole("button", { name: /Watering/ }).textContent).not.toContain("Working…");
    act(() => runState.finish({ conversationId: "c1", background: true, cancelled: false, failed: false }));
    expect(screen.getByRole("button", { name: /Bed layout/ }).textContent).toContain("New reply");
    runState.reset();
  });
});

describe("Deleting a project", () => {
  it("is offered on right-click in the sidebar", async () => {
    const onDeleteProject = vi.fn();
    const onNewChatInProject = vi.fn();
    sidebar({ onDeleteProject, onNewChatInProject });
    const row = within(screen.getByRole("navigation", { name: "Projects" })).getByRole("button", { name: /Garden/ });
    fireEvent.contextMenu(row);
    await userEvent.click(screen.getByRole("menuitem", { name: "Delete Project…" }));
    expect(onDeleteProject).toHaveBeenCalledWith("p1");
    fireEvent.contextMenu(row);
    await userEvent.click(screen.getByRole("menuitem", { name: "New Chat in Project" }));
    expect(onNewChatInProject).toHaveBeenCalledWith("p1");
  });

  it("keeps chats by default, can delete them too, and says the folder is untouched", async () => {
    const user = userEvent.setup();
    const onDelete = vi.fn();
    const p = { ...garden, workspace: "/Users/me/code/garden" };
    const { rerender } = render(<DeleteProjectDialog project={p} chatCount={3} wikiPages={2} onClose={() => {}} onDelete={onDelete} />);
    expect(screen.getByText(/so is its wiki \(2 pages\)/)).toBeTruthy();
    expect(screen.getByText(/is touched/).textContent).toContain("/Users/me/code/garden");
    await user.click(screen.getByRole("button", { name: "Delete Project" }));
    expect(onDelete).toHaveBeenLastCalledWith(false);
    await user.click(screen.getByRole("radio", { name: "Delete them too" }));
    await user.click(screen.getByRole("button", { name: "Delete Project and 3 Chats" }));
    expect(onDelete).toHaveBeenLastCalledWith(true);
    rerender(<DeleteProjectDialog project={garden} chatCount={0} onClose={() => {}} onDelete={onDelete} />);
    expect(screen.queryByRole("radio")).toBeNull();
    expect(screen.queryByText(/is touched/)).toBeNull();
  });
});

describe("Creating a project", () => {
  it("asks for a name, the goal and a folder before creating it", async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn(async () => {});
    const onChooseFolder = vi.fn(async () => "/Users/me/code/breakout");
    render(<NewProjectDialog open onClose={() => {}} onCreate={onCreate} onChooseFolder={onChooseFolder} />);
    const create = screen.getByRole("button", { name: "Create Project" });
    expect((create as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole("button", { name: "Choose…" }));
    expect((screen.getByRole("textbox", { name: "Name" }) as HTMLInputElement).value).toBe("breakout");
    await user.type(screen.getByRole("textbox", { name: "What are you trying to get done?" }), "Ship a Breakout game. ");
    await user.click(create);
    expect(onCreate).toHaveBeenCalledWith({
      draft: { name: "breakout", goal: "Ship a Breakout game.", instructions: "", workspace: "/Users/me/code/breakout", model: null, files: [] },
    });
  });

  it("keeps a typed name and shows errors", async () => {
    const user = userEvent.setup();
    const onCreate = vi.fn(async () => Promise.reject(new Error("A project needs a name.")));
    render(<NewProjectDialog open onClose={() => {}} onCreate={onCreate} onChooseFolder={async () => "/x/y"} />);
    await user.type(screen.getByRole("textbox", { name: "Name" }), "Taxes");
    await user.click(screen.getByRole("button", { name: "Choose…" }));
    expect((screen.getByRole("textbox", { name: "Name" }) as HTMLInputElement).value).toBe("Taxes");
    await user.click(screen.getByRole("button", { name: "Create Project" }));
    expect(onCreate).toHaveBeenCalled();
    expect((await screen.findByRole("alert")).textContent).toContain("A project needs a name.");
  });

  it("names a project after its folder", () => {
    expect(folderName("/Users/me/code/breakout/")).toBe("breakout");
  });
});

describe("Context meter", () => {
  it("shows each layer, what was cut, and what is left for the chat", async () => {
    const { CONTEXT_ROOMY, CONTEXT_TIGHT } = await import("../ui/contextFixture");
    const h = {
      onSave: vi.fn(async () => {}),
      onDelete: vi.fn(),
      onNewChat: vi.fn(),
      onOpenChat: vi.fn(),
      onChooseFolder: vi.fn(async () => null),
    };
    const { unmount } = render(<ProjectView project={garden} chats={[]} models={[model]} {...h} contextFixture={CONTEXT_ROOMY} initialTab="settings" />);
    const meter = screen.getByRole("region", { name: "Context" });
    expect(within(meter).getByText(/qwen4/)).toBeTruthy();
    expect(within(meter).getByText("3.2k tokens of 11k tokens")).toBeTruthy();
    expect(within(meter).getByText("19k tokens")).toBeTruthy();
    expect(within(meter).getByText("Project brief")).toBeTruthy();
    expect(within(meter).getByText(/Cut to fit this window: project files/)).toBeTruthy();
    expect(within(meter).getByText(/This week: 41 min of model time over 184 steps/)).toBeTruthy();
    expect(within(meter).queryByRole("status")).toBeNull();
    unmount();
    render(<ProjectView project={garden} chats={[]} models={[model]} {...h} contextFixture={CONTEXT_TIGHT} initialTab="settings" />);
    const tight = screen.getByRole("region", { name: "Context" });
    expect(within(tight).getByRole("status").textContent).toMatch(/Less than half the window/);
    expect(within(tight).getByText(/Tools \(estimate\)/)).toBeTruthy();
  });
});

describe("Goal, first steps and brief", () => {
  const h = () => ({
    onSave: vi.fn(async () => {}),
    onDelete: vi.fn(),
    onNewChat: vi.fn(),
    onOpenChat: vi.fn(),
    onChooseFolder: vi.fn(async () => null),
  });

  it("saves the goal, and starts or dismisses first steps", async () => {
    const user = userEvent.setup();
    const handlers = h();
    const onStarter = vi.fn();
    const onSuggest = vi.fn();
    const project: Project = {
      ...garden,
      goal: "Grow tomatoes.",
      starters: [
        { title: "Plan the beds", brief: "Propose what goes in each bed." },
        { title: "Sowing calendar", brief: "List sowing weeks." },
      ],
    };
    render(<ProjectView project={project} chats={[]} models={[model]} {...handlers} onStarter={onStarter} onSuggest={onSuggest} briefFixture="## Status\nJust started." />);
    const steps = screen.getByRole("region", { name: "First steps" });
    expect(within(steps).getByText("Propose what goes in each bed.")).toBeTruthy();
    await user.click(within(steps).getByRole("button", { name: "Start Plan the beds" }));
    expect(onStarter).toHaveBeenCalledWith(0, "start");
    await user.click(within(steps).getByRole("button", { name: "Queue Plan the beds" }));
    expect(onStarter).toHaveBeenCalledWith(0, "queue");
    await user.click(within(steps).getByRole("button", { name: "Dismiss Sowing calendar" }));
    expect(onStarter).toHaveBeenCalledWith(1, "dismiss");
    await user.click(within(steps).getByRole("button", { name: "Suggest Again" }));
    expect(onSuggest).toHaveBeenCalled();

    const goal = screen.getByRole("textbox", { name: "Project goal" });
    await user.clear(goal);
    await user.type(goal, "Grow more tomatoes.{Enter}");
    expect(handlers.onSave).toHaveBeenCalledWith(expect.objectContaining({ goal: "Grow more tomatoes." }));

    const brief0 = screen.getByRole("region", { name: "Brief" });
    expect(within(brief0).getByText(/Just started\./)).toBeTruthy();
    await user.click(within(brief0).getByRole("button", { name: "Edit brief" }));
    const brief = screen.getByRole("textbox", { name: "Project brief" }) as HTMLTextAreaElement;
    expect(brief.value).toContain("Just started.");
  });

  it("shows planning in progress and plan errors", () => {
    const project: Project = { ...garden, goal: "Grow tomatoes." };
    const { unmount } = render(<ProjectView project={project} chats={[]} models={[model]} {...h()} kickoff={{ pending: true, error: null }} onSuggest={() => {}} briefFixture="" />);
    expect(within(screen.getByRole("region", { name: "First steps" })).getByRole("status").textContent).toMatch(/Reading the goal/);
    unmount();
    render(<ProjectView project={project} chats={[]} models={[model]} {...h()} kickoff={{ pending: false, error: "Pick a model for the project first." }} onSuggest={() => {}} briefFixture="" />);
    expect(screen.getByRole("alert").textContent).toBe("Pick a model for the project first.");
    expect(screen.getByRole("button", { name: "Suggest First Steps" })).toBeTruthy();
  });

  it("hides first steps when there is no goal and nothing suggested", () => {
    render(<ProjectView project={garden} chats={[]} models={[model]} {...h()} briefFixture="" />);
    expect(screen.queryByRole("region", { name: "First steps" })).toBeNull();
  });
});

describe("Threads", () => {
  const thread = (id: string, state: Thread["state"], extra: Partial<Thread> = {}): Thread => ({
    id,
    projectId: "p1",
    title: `Thread ${id}`,
    state,
    brief: `Brief ${id}`,
    report: null,
    branch: null,
    workspace: null,
    changed: [],
    queuePos: null,
    updatedAt: new Date().toISOString(),
    ...extra,
  });
  const h = () => ({
    onSave: vi.fn(async () => {}),
    onDelete: vi.fn(),
    onNewChat: vi.fn(),
    onOpenChat: vi.fn(),
    onChooseFolder: vi.fn(async () => null),
  });

  it("starts or queues a new thread from the page", async () => {
    const user = userEvent.setup();
    const onStartThread = vi.fn(async () => {});
    render(<ProjectView project={garden} chats={[]} models={[model]} {...h()} briefFixture="" onStartThread={onStartThread} />);
    const box = screen.getByRole("textbox", { name: "What should the thread do?" });
    await user.type(box, "Add sound effects");
    await user.click(screen.getByRole("button", { name: "Queue" }));
    expect(onStartThread).toHaveBeenCalledWith("Add sound effects", true);
    await user.type(box, "Fix the paddle");
    await user.click(screen.getByRole("button", { name: "Start Thread" }));
    expect(onStartThread).toHaveBeenCalledWith("Fix the paddle", false);
  });

  it("lists threads by state, offers review actions, and keeps other chats apart", async () => {
    const user = userEvent.setup();
    const handlers = h();
    const onMerge = vi.fn(async () => {});
    const onDiscard = vi.fn(async () => Promise.reject(new Error("the main checkout has uncommitted changes")));
    const onRun = vi.fn();
    const threads = [
      thread("t1", "review", { report: "Added beep.wav.", branch: "outrein/add-sound", changed: ["src/sound.ts", "beep.wav"] }),
      thread("t2", "queued"),
      thread("t3", "done", { report: "Paddle is faster." }),
    ];
    render(
      <ProjectView
        project={garden}
        chats={[chat("t1", "Thread t1", "p1"), chat("c9", "Just asking", "p1")]}
        models={[model]}
        {...handlers}
        briefFixture=""
        threads={threads}
        onRunThread={onRun}
        onMergeThread={onMerge}
        onDiscardThread={onDiscard}
      />,
    );
    const list = screen.getByRole("region", { name: "Threads" });
    const review = within(list).getByRole("listitem", { name: "Thread t1, Ready for review" });
    expect(within(review).getByText(/outrein\/add-sound · 2 files changed/)).toBeTruthy();
    await user.click(within(review).getByRole("button", { name: "Merge" }));
    expect(onMerge).toHaveBeenCalledWith(threads[0]);
    await user.click(within(review).getByRole("button", { name: "Discard" }));
    expect((await within(review).findByRole("alert")).textContent).toContain("uncommitted changes");
    await user.click(within(list).getByRole("button", { name: "Run Now" }));
    expect(onRun).toHaveBeenCalledWith(threads[1]);
    expect(within(list).getByText("Paddle is faster.")).toBeTruthy();
    await user.click(within(list).getByRole("button", { name: "Thread t3" }));
    expect(handlers.onOpenChat).toHaveBeenCalledWith("t3");
    const others = screen.getByRole("navigation", { name: "Chats in Garden" });
    expect(within(others).queryByText("Thread t1")).toBeNull();
    expect(within(others).getByText("Just asking")).toBeTruthy();
  });

  it("offers Run Now only when nothing is working", () => {
    render(<ProjectView project={garden} chats={[]} models={[model]} {...h()} briefFixture="" threads={[thread("a", "working"), thread("b", "queued")]} onRunThread={() => {}} />);
    expect(screen.queryByRole("button", { name: "Run Now" })).toBeNull();
  });
});
