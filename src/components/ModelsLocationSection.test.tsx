import { describe, expect, it, vi } from "vitest";
import { render, screen, within } from "@testing-library/react";
import type { ModelsLocationStatus } from "../api";
import { ModelsLocationSection } from "./ModelsLocationSection";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

const base: ModelsLocationStatus = {
  path: "~/Library/Application Support/com.outrein.app",
  defaultPath: "~/Library/Application Support/com.outrein.app",
  custom: false,
  available: true,
  message: null,
  bytes: 9_200_000_000,
  pendingRemove: null,
  moving: false,
};

describe("models location", () => {
  it("shows the folder and a way to change it", () => {
    render(<ModelsLocationSection fixture={base} />);
    const section = within(screen.getByRole("region", { name: "Models location" }));
    expect(section.getByText(/com.outrein.app/)).toBeTruthy();
    expect(section.getByRole("button", { name: "Choose folder…" })).toBeTruthy();
    expect(section.queryByRole("button", { name: "Use default" })).toBeNull();
  });

  it("offers a move with a progress bar", () => {
    render(
      <ModelsLocationSection
        fixture={{ ...base, custom: true, path: "/Volumes/Models" }}
        progressFixture={{ label: "keep.gguf", done: 50, total: 100 }}
      />,
    );
    expect(screen.getByRole("progressbar", { name: "Moving models" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
  });

  it("shows a move that was started before Settings was opened", () => {
    render(<ModelsLocationSection fixture={{ ...base, moving: true }} />);
    expect(screen.getByRole("progressbar", { name: "Moving models" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Stop" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Choose folder…" }).hasAttribute("disabled")).toBe(true);
  });

  it("says when the chosen folder isn't available, without hiding the path", () => {
    render(
      <ModelsLocationSection
        fixture={{
          ...base,
          custom: true,
          available: false,
          path: "/Volumes/SSD/OutreinModels",
          message:
            "Models are expected in /Volumes/SSD/OutreinModels, which isn't available. Connect the drive, choose another folder, or go back to the default. Outrein won't download models into the default folder while this one is chosen.",
        }}
      />,
    );
    expect(screen.getByRole("status").textContent).toContain("/Volumes/SSD/OutreinModels");
    expect(screen.getByRole("button", { name: "Wait for the drive" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Choose another folder…" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Use default" })).toBeTruthy();
  });
});
