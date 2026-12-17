import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it } from "vitest";
import { PipProvider } from "../art/PipPreferences";
import { SidebarPip } from "../art/SidebarPip";
import { PipGallery } from "./PipGallery";

it("previews gestures independently and remembers the sidebar settings", async () => {
  const user = userEvent.setup();
  const view = <PipProvider><PipGallery /><SidebarPip /></PipProvider>;
  const select = async (name: string, value: string) => {
    await user.click(screen.getByRole("combobox", { name }));
    await user.click(await screen.findByRole("option", { name: value }));
  };
  const { unmount } = render(view);
  await select("Sidebar gestures", "Every 15 seconds");
  await select("Style", "Pixel");
  expect(document.querySelector(".pip-brand .pip-idle")).toBeTruthy();
  await select("Style", "Still");
  expect(document.querySelector(".pip-brand [data-still]")).toBeTruthy();
  await select("Style", "Hidden");
  expect(document.querySelector(".pip-brand")).toBeNull();
  await select("Preview", "Hop");
  const first = document.querySelector('[data-gesture="hop"]');
  expect(first).toBeTruthy();
  await user.click(screen.getByText("Replay"));
  expect(first?.isConnected).toBe(false);
  unmount();
  render(view);
  expect(document.querySelector(".pip-brand")).toBeNull();
  expect(screen.getByText("Every 15 seconds")).toBeTruthy();
  localStorage.removeItem("outrein.pip");
});

it("shows a single illustrated scene at a time in the gallery", async () => {
  const user = userEvent.setup();
  const { container } = render(<PipProvider><PipGallery /></PipProvider>);
  for (const name of ["Journal", "Memory", "Project", "Lab", "Subagents", "Search", "Empty", "Settings"]) {
    await user.click(screen.getByRole("combobox", { name: "Preview" }));
    await user.click(await screen.findByRole("option", { name }));
    expect(container.querySelectorAll(".pip-scene")).toHaveLength(1);
    expect(container.querySelector(".pip-scene")?.getAttribute("data-scene")).toBe(name.toLowerCase());
  }
});
