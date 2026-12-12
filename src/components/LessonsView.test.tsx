import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { BUILTIN_PACK } from "../lessons/builtin";
import { LessonsView } from "./LessonsView";

describe("lesson player", () => {
  it("deep-links the temperature lesson with the preset dials", async () => {
    const user = userEvent.setup();
    const onTry = vi.fn();
    render(
      <LessonsView
        modelCount={0}
        onTry={onTry}
        pack={BUILTIN_PACK}
        initialLessonId="temperature"
        initialStep={1}
      />,
    );
    expect(screen.getByRole("heading", { name: "What temperature really does" })).toBeTruthy();
    expect(screen.getByText(/No model is installed/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /Open the lab at temperature 0 and 1/ }));
    expect(onTry).toHaveBeenCalledWith("lab", {
      dial: "temperature",
      temperatureA: 0,
      temperatureB: 1,
      repetitions: 3,
    });
  });

  it("explains a wrong check and accepts the right one", async () => {
    const user = userEvent.setup();
    render(
      <LessonsView
        modelCount={1}
        onTry={() => {}}
        pack={BUILTIN_PACK}
        initialLessonId="temperature"
        initialStep={2}
      />,
    );
    await user.click(screen.getByRole("radio", { name: /Read a longer context window/ }));
    expect(screen.getByRole("status").textContent).toMatch(/Not quite/);
    expect(screen.getByRole("status").textContent).toMatch(/next-word/);
    expect((screen.getByRole("button", { name: "Done" }) as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole("radio", { name: /less likely next word/ }));
    expect(screen.getByRole("status").textContent).toMatch(/That’s the one/);
    expect((screen.getByRole("button", { name: "Done" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("lists the pack with a progress count", () => {
    render(
      <LessonsView
        modelCount={2}
        onTry={() => {}}
        pack={BUILTIN_PACK}
        initialProgress={[
          { lessonId: "confidence", progress: { schema: 1, step: 2, completed: true, answers: { check: "unsure" } } },
        ]}
      />,
    );
    expect(screen.getByText("1 of 6 finished")).toBeTruthy();
    expect(screen.getByRole("option", { name: /Reading token confidence/ }).textContent).toMatch(/Finished/);
    expect(screen.getByRole("option", { name: /What temperature really does/ })).toBeTruthy();
  });
});
