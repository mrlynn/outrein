import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PACK_PREVIEW, SKILL_SETTINGS, SLASH_COMMANDS } from "../skills/fixture";

afterEach(() => cleanup());

const setSkillEnabled = vi.fn(() => Promise.resolve());
const setSkillsEnabled = vi.fn(() => Promise.resolve());
const createSkill = vi.fn(() => Promise.resolve(SKILL_SETTINGS.skills[1]));
const setSkillInvocation = vi.fn(() => Promise.resolve());
const previewSkillPack = vi.fn(() => Promise.resolve(PACK_PREVIEW));
const installSkillPack = vi.fn(() => Promise.resolve(SKILL_SETTINGS.packs![0]));
const readSkillPackFile = vi.fn(() => Promise.resolve("# TDD\n\nRed, green, refactor."));
const discardSkillPack = vi.fn(() => Promise.resolve());
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      getSkillSettings: () => Promise.resolve(SKILL_SETTINGS),
      setSkillEnabled: (...args: unknown[]) => setSkillEnabled(...(args as [])),
      setSkillsEnabled: (...args: unknown[]) => setSkillsEnabled(...(args as [])),
      createSkill: (...args: unknown[]) => createSkill(...(args as [])),
      setSkillInvocation: (...args: unknown[]) => setSkillInvocation(...(args as [])),
      previewSkillPack: (...args: unknown[]) => previewSkillPack(...(args as [])),
      installSkillPack: (...args: unknown[]) => installSkillPack(...(args as [])),
      readSkillPackFile: (...args: unknown[]) => readSkillPackFile(...(args as [])),
      discardSkillPack: (...args: unknown[]) => discardSkillPack(...(args as [])),
    },
  };
});

const { SkillsSection, skillSlug } = await import("./SkillsSection");
const { Composer, slashMatches } = await import("./Composer");

describe("Skills settings", () => {
  it("lists project and library skills, switches one off, and creates a new one", async () => {
    const user = userEvent.setup();
    render(<SkillsSection workspace="/Users/you/code/app" />);
    const list = await screen.findByRole("list", { name: "Skills" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(3);
    expect(within(list).getByText("Project")).toBeTruthy();
    expect(within(list).getAllByText("1 more file")).toHaveLength(2);

    await user.click(screen.getByRole("switch", { name: "Enable review" }));
    expect(setSkillEnabled).toHaveBeenCalledWith("review", false);

    await user.click(screen.getByRole("switch", { name: "Let the model load skills" }));
    expect(setSkillsEnabled).toHaveBeenCalledWith(false);

    await user.click(screen.getByRole("button", { name: "New skill" }));
    await user.type(screen.getByLabelText("Name (typed after /)"), "Bug Report");
    expect(screen.getByText("Saved as /bug-report")).toBeTruthy();
    await user.type(screen.getByLabelText("When to use it (the model reads this)"), "Write a bug report");
    await user.type(screen.getByLabelText("Instructions"), "Steps, expected, actual.");
    await user.click(screen.getByRole("button", { name: "Save skill" }));
    expect(createSkill).toHaveBeenCalledWith("Bug Report", "Write a bug report", "Steps, expected, actual.");
  });

  it("shows installed packs and lets a pack skill be picked by the model", async () => {
    const user = userEvent.setup();
    render(<SkillsSection workspace={null} />);
    const pack = await screen.findByLabelText("Pack gstack");
    expect(within(pack).getByText(/3 skills · 2 on · 1 the model can pick/)).toBeTruthy();
    expect(within(pack).getAllByRole("listitem")).toHaveLength(3);
    await user.click(within(pack).getByRole("switch", { name: "Model can pick plan-eng-review" }));
    expect(setSkillInvocation).toHaveBeenCalledWith("plan-eng-review", "auto");
  });

  it("looks up a pack, lets the person read a skill, and installs the picked ones", async () => {
    const user = userEvent.setup();
    render(<SkillsSection workspace="/Users/you/code/app" />);
    await user.click(await screen.findByRole("button", { name: "Add from GitHub…" }));
    await user.type(screen.getByLabelText("Repository"), "mattpocock/skills");
    await user.click(screen.getByRole("button", { name: "Look up" }));
    expect(previewSkillPack).toHaveBeenCalledWith("mattpocock/skills", "/Users/you/code/app");
    const list = await screen.findByRole("list", { name: "Skills in the pack" });
    expect(within(list).getAllByRole("checkbox")).toHaveLength(4);
    // Clashing skills start unticked; the others start ticked.
    expect((screen.getByRole("checkbox", { name: "Install retro" }) as HTMLInputElement).checked).toBe(false);
    expect(screen.getByText(/installed first and wins/)).toBeTruthy();
    expect(screen.getByLabelText("Notes for diagnosing-bugs")).toBeTruthy();

    await user.click(within(list).getAllByRole("button", { name: "Read" })[1]);
    expect(readSkillPackFile).toHaveBeenCalledWith("0000-preview", "skills/engineering/tdd/SKILL.md");
    expect(await screen.findByText(/Red, green, refactor/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Back to the list" }));

    await user.click(screen.getByRole("checkbox", { name: "Install diagnosing-bugs" }));
    await user.click(screen.getByRole("button", { name: "Install 2" }));
    expect(installSkillPack).toHaveBeenCalledWith("0000-preview", ["code-review", "tdd"]);
  });

  it("makes names typeable after a slash", () => {
    expect(skillSlug(" Code Review! ")).toBe("code-review");
  });
});

function SlashHarness({ onSend }: { onSend: (text: string) => void }) {
  const [value, setValue] = useState("");
  return (
    <Composer
      value={value}
      onChange={setValue}
      onSend={() => onSend(value)}
      onStop={() => {}}
      busy={false}
      placeholder="Message"
      commands={SLASH_COMMANDS}
    />
  );
}

describe("Slash commands", () => {
  it("matches by prefix first, then anywhere, and only while the command is bare", () => {
    expect(slashMatches("/re", SLASH_COMMANDS).map((c) => c.name)).toEqual(["review", "release-notes"]);
    expect(slashMatches("/notes", SLASH_COMMANDS).map((c) => c.name)).toEqual(["release-notes"]);
    expect(slashMatches("/review the parser", SLASH_COMMANDS)).toEqual([]);
    expect(slashMatches("hello /re", SLASH_COMMANDS)).toEqual([]);
    expect(slashMatches("/", SLASH_COMMANDS)).toHaveLength(2);
  });

  it("completes the highlighted skill with the keyboard, then sends", async () => {
    const user = userEvent.setup();
    const onSend = vi.fn();
    render(<SlashHarness onSend={onSend} />);
    const input = screen.getByRole("textbox", { name: "Message" });
    await user.type(input, "/re");
    const menu = screen.getByRole("listbox", { name: "Skills" });
    expect(within(menu).getAllByRole("option")).toHaveLength(2);
    expect(within(menu).getByRole("option", { selected: true }).textContent).toContain("/review");
    await user.keyboard("{ArrowDown}{Enter}");
    expect((input as HTMLTextAreaElement).value).toBe("/release-notes ");
    expect(screen.queryByRole("listbox")).toBeNull();
    expect(onSend).not.toHaveBeenCalled();
    await user.type(input, "v2.1{Enter}");
    expect(onSend).toHaveBeenCalledWith("/release-notes v2.1");
  });

  it("closes the menu on Escape so Return sends what was typed", async () => {
    const user = userEvent.setup();
    const onSend = vi.fn();
    render(<SlashHarness onSend={onSend} />);
    const input = screen.getByRole("textbox", { name: "Message" });
    await user.type(input, "/rev");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
    await user.keyboard("{Enter}");
    expect(onSend).toHaveBeenCalledWith("/rev");
  });
});
