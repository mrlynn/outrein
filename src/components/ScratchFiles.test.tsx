import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Message, ToolCall } from "../api";
import { ToolCallCard, savedFile, svgPreview } from "./ToolCallCard";
import { ScratchSection } from "./ScratchSection";

const write: ToolCall = { id: "w1", name: "write_file", arguments: { path: "robot.svg", content: "<svg xmlns='http://www.w3.org/2000/svg'/>" } };

function toolResult(content: string, toolOk = true): Message {
  return { id: "r1", role: "tool", content, toolOk, toolCallId: "w1", createdAt: "" } as unknown as Message;
}

describe("files the agent saved", () => {
  it("finds the file a write or an image tool saved", () => {
    expect(savedFile(write, toolResult("Wrote 40 bytes to robot.svg"))).toBe("robot.svg");
    expect(savedFile(write, toolResult("Error: denied", false))).toBeNull();
    expect(savedFile(write, toolResult("Staged robot.svg for review"))).toBeNull();
    const img: ToolCall = { id: "i1", name: "image_generate", arguments: { prompt: "a fox" } };
    expect(savedFile(img, toolResult("Saved images/a-fox.png (64×48, 3 KB) with Draw Things in 2.0 s."))).toBe("images/a-fox.png");
  });

  it("previews an SVG as an image URL", () => {
    const url = svgPreview(write, "robot.svg");
    expect(url).toMatch(/^data:image\/svg\+xml/);
    expect(svgPreview({ ...write, arguments: { path: "a.txt", content: "<svg/>" } }, "a.txt")).toBeNull();
  });

  it("offers Open, Show in Finder and Save As for a saved file", async () => {
    const user = userEvent.setup();
    const actions = { scratch: true, open: vi.fn(), reveal: vi.fn(), saveAs: vi.fn() };
    render(
      <ToolCallCard
        call={write}
        result={toolResult("Wrote 40 bytes to robot.svg")}
        awaitingApproval={false}
        running={false}
        onDecide={() => {}}
        fileActions={actions}
      />,
    );
    expect(screen.getByAltText("Preview of robot.svg")).toBeTruthy();
    expect(screen.getByText("in scratch")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Open" }));
    await user.click(screen.getByRole("button", { name: "Show in Finder" }));
    await user.click(screen.getByRole("button", { name: "Save As…" }));
    expect(actions.open).toHaveBeenCalledWith("robot.svg");
    expect(actions.reveal).toHaveBeenCalledWith("robot.svg");
    expect(actions.saveAs).toHaveBeenCalledWith("robot.svg");
  });

  it("shows the scratch retention setting", () => {
    render(<ScratchSection fixture={{ retentionDays: 30 }} />);
    expect(screen.getByText("Remove after 30 days unused")).toBeTruthy();
  });
});
