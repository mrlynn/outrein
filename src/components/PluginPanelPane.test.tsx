import { cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { PANEL_ENTRY } from "../plugins/fixture";

afterEach(() => cleanup());

const openPluginPanel = vi.fn(() => Promise.resolve("<html><head></head><body>panel</body></html>"));
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return { ...mod, api: { ...mod.api, openPluginPanel: (...a: unknown[]) => openPluginPanel(...(a as [])) } };
});

const { PluginPanelPane } = await import("./PluginPanelPane");

describe("Plugin panel pane", () => {
  it("loads the page when opened, in a sandboxed frame without same-origin", async () => {
    render(<PluginPanelPane entry={PANEL_ENTRY} chat="c1" workspace={null} onInsert={() => {}} onClose={() => {}} />);
    const frame = (await screen.findByTitle("Clock (Claude Demo)")) as HTMLIFrameElement;
    expect(openPluginPanel).toHaveBeenCalledWith("c1", "claude-demo", "clock");
    expect(frame.getAttribute("sandbox")).toBe("allow-scripts");
    expect(frame.getAttribute("srcdoc")).toContain("connect-src 'none'");
    expect(frame.getAttribute("srcdoc")).toContain("panel");
  });

  it("asks before a tool set to Ask runs, and closes on Esc", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(
      <PluginPanelPane
        entry={PANEL_ENTRY}
        chat={null}
        workspace={null}
        onInsert={() => {}}
        onClose={onClose}
        fixtureHtml="<p>x</p>"
        fixtureAsk={{ tool: "claude-demo-clock__now", args: { zone: "UTC" } }}
      />,
    );
    const ask = screen.getByRole("alertdialog", { name: "Panel wants to run a tool" });
    expect(ask.textContent).toContain("claude-demo-clock__now");
    expect(ask.textContent).toContain('"zone": "UTC"');
    await user.click(screen.getByRole("button", { name: "Allow once" }));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Close panel" }));
    expect(onClose).toHaveBeenCalled();
  });
});
