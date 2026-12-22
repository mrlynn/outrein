import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Sidebar, type Section } from "./Sidebar";
import { StaticFeatures } from "../features";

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
  it("renders one brand image above New chat", () => {
    renderSidebar("chat");
    const bird = document.querySelector(".pip-brand > .pip")!;
    expect(bird.parentElement?.childElementCount).toBe(1);
    expect(bird.classList.contains("engraved-idle")).toBe(true);
  });

  it("activates a Lab section with Space and does not nest the Lab nav", async () => {
    const user = userEvent.setup();
    const onSection = renderSidebar("explore");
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
    expect(screen.getByRole("button", { name: "Model hub" })).toBeTruthy();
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

  it("opens and closes Model Lab", async () => {
    const user = userEvent.setup();
    localStorage.removeItem("outrein.labOpen");
    renderSidebar("chat");
    const toggle = screen.getByRole("button", { name: "Model Lab" });
    expect(toggle.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByRole("button", { name: "Compare" })).toBeNull();
    await user.click(toggle);
    expect(screen.getByRole("button", { name: "Compare" })).toBeTruthy();
  });

  it("starts a new chat from the button", async () => {
    const user = userEvent.setup();
    const onNewChat = vi.fn();
    renderSidebar("chat", vi.fn(), false, onNewChat);
    await user.click(screen.getByRole("button", { name: "New chat" }));
    expect(onNewChat).toHaveBeenCalled();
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
