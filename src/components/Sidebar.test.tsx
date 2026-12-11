import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Sidebar, type Section } from "./Sidebar";

const status = { modelCount: 2, reachable: ["Ollama"], unreachable: [], loading: false };

function renderSidebar(section: Section, onSection = vi.fn()) {
  const searchRef = { current: null };
  render(
    <Sidebar
      conversations={[]}
      selectedId={null}
      search=""
      onSearch={() => {}}
      searchRef={searchRef}
      onSelect={() => {}}
      onDelete={() => {}}
      onRename={() => {}}
      onOpenSettings={() => {}}
      status={status}
      section={section}
      onSection={onSection}
    />,
  );
  return onSection;
}

describe("Sidebar", () => {
  it("activates a section with Space and does not nest the section nav", async () => {
    const user = userEvent.setup();
    const onSection = renderSidebar("explore");
    const sections = screen.getByRole("navigation", { name: "Sections" });
    expect(sections.parentElement?.closest("nav")).toBeNull();
    screen.getByRole("button", { name: "Compare" }).focus();
    await user.keyboard(" ");
    expect(onSection).toHaveBeenCalledWith("compare");
  });

  it("keeps Chats as a sibling landmark, not a wrapper around Sections", () => {
    renderSidebar("chat");
    const sections = screen.getByRole("navigation", { name: "Sections" });
    const chats = screen.getByRole("navigation", { name: "Chats" });
    expect(sections.contains(chats)).toBe(false);
    expect(chats.contains(sections)).toBe(false);
  });
});
