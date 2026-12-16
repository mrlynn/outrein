import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ProjectPicker } from "./ProjectPicker";
import type { Project } from "../api";

const P = (id: string, name: string) => ({ id, name }) as Project;
const projects = [P("p1", "Garden"), P("p2", "Kitchen")];

describe("ProjectPicker", () => {
  it("names the project a new chat was started in", () => {
    render(<ProjectPicker projects={projects} currentId="p1" onOpen={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Project: Garden" })).toBeTruthy();
  });

  it("says No project when there is none", () => {
    render(<ProjectPicker projects={projects} currentId={null} onOpen={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Project: No project" })).toBeTruthy();
  });

  it("goes to the project's page from a saved chat", async () => {
    const onOpen = vi.fn();
    render(<ProjectPicker projects={projects} currentId={null} onOpen={onOpen} />);
    await userEvent.click(screen.getByRole("button", { name: /Project:/ }));
    expect(screen.queryByRole("menuitem", { name: "No project" })).toBeNull();
    await userEvent.click(screen.getByRole("menuitem", { name: "Kitchen" }));
    expect(onOpen).toHaveBeenCalledWith("p2");
  });

  it("moves an unsent new chat between projects instead of leaving it", async () => {
    const onOpen = vi.fn();
    const onChoose = vi.fn();
    render(<ProjectPicker projects={projects} currentId="p1" onOpen={onOpen} onChoose={onChoose} />);
    await userEvent.click(screen.getByRole("button", { name: /Project:/ }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Kitchen" }));
    expect(onChoose).toHaveBeenCalledWith("p2");
    expect(onOpen).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("button", { name: /Project:/ }));
    await userEvent.click(screen.getByRole("menuitem", { name: "No project" }));
    expect(onChoose).toHaveBeenLastCalledWith(null);

    await userEvent.click(screen.getByRole("button", { name: /Project:/ }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Open Garden" }));
    expect(onOpen).toHaveBeenCalledWith("p1");
  });
});
