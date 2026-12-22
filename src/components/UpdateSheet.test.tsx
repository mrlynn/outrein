import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import { UpdateSheet } from "./UpdateSheet";

const openUrl = vi.fn(() => Promise.resolve());
const isTauri = vi.fn(() => false);

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: (...args: unknown[]) => openUrl(...args) }));
vi.mock("@tauri-apps/api/core", () => ({ isTauri: () => isTauri() }));

const NOTES = `## What's new

Outrein can now **update itself**. See the [changelog](https://github.com/mrlynn/outrein/blob/main/CHANGELOG.md).

- Quiet checks after launch
- Restart when *you* are ready
- Run \`outrein --version\`
`;

beforeEach(() => {
  openUrl.mockClear();
  isTauri.mockReturnValue(false);
});

it("offers Restart to Update and warns when work is still going", async () => {
  const user = userEvent.setup();
  const onRestart = vi.fn();
  render(
    <UpdateSheet
      open
      version="0.4.0"
      currentVersion="0.3.0"
      notes="Faster starts."
      downloaded
      busyMessage="Outrein is still working on a reply. Restart when it finishes."
      error={null}
      working={false}
      onClose={() => {}}
      onDownload={() => {}}
      onRestart={onRestart}
    />,
  );
  expect(screen.getByText("Update ready")).toBeTruthy();
  expect(screen.getByText("Faster starts.")).toBeTruthy();
  expect(screen.getByRole("status").textContent).toMatch(/reply/);
  await user.click(screen.getByRole("button", { name: "Restart to Update" }));
  expect(onRestart).toHaveBeenCalledOnce();
});

it("renders release notes as formatted markdown", () => {
  render(
    <UpdateSheet
      open
      version="0.4.0"
      currentVersion="0.3.0"
      notes={NOTES}
      downloaded
      busyMessage={null}
      error={null}
      working={false}
      onClose={() => {}}
      onDownload={() => {}}
      onRestart={() => {}}
    />,
  );
  expect(screen.getByRole("heading", { name: "What's new" })).toBeTruthy();
  expect(screen.getByText("update itself").tagName).toBe("STRONG");
  expect(screen.getByText("you").tagName).toBe("EM");
  expect(screen.getByText("outrein --version").tagName).toBe("CODE");
  expect(screen.getAllByRole("listitem")).toHaveLength(3);
  expect(screen.queryByText(/^- /)).toBeNull();
  expect(screen.queryByText(/## What's new/)).toBeNull();
  const link = screen.getByRole("link", { name: "changelog" });
  expect(link.getAttribute("href")).toBe("https://github.com/mrlynn/outrein/blob/main/CHANGELOG.md");
});

it("opens a notes link in the default browser", async () => {
  const user = userEvent.setup();
  isTauri.mockReturnValue(true);
  render(
    <UpdateSheet
      open
      version="0.4.0"
      currentVersion="0.3.0"
      notes={NOTES}
      downloaded
      busyMessage={null}
      error={null}
      working={false}
      onClose={() => {}}
      onDownload={() => {}}
      onRestart={() => {}}
    />,
  );
  await user.click(screen.getByRole("link", { name: "changelog" }));
  expect(openUrl).toHaveBeenCalledWith("https://github.com/mrlynn/outrein/blob/main/CHANGELOG.md");
});

it("does not execute raw HTML in the notes", () => {
  render(
    <UpdateSheet
      open
      version="0.4.0"
      currentVersion="0.3.0"
      notes={'Hello <img src="x" onerror="alert(1)"> <script>alert(1)</script> [bad](javascript:alert(1))'}
      downloaded
      busyMessage={null}
      error={null}
      working={false}
      onClose={() => {}}
      onDownload={() => {}}
      onRestart={() => {}}
    />,
  );
  expect(document.querySelector("img")).toBeNull();
  expect(document.querySelector("script")).toBeNull();
  expect(screen.queryByRole("link", { name: "bad" })).toBeNull();
  expect(screen.getByTestId("update-notes").textContent).toMatch(/<img/);
  expect(screen.getByTestId("update-notes").textContent).toMatch(/<script>/);
});
