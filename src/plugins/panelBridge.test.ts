import { describe, expect, it, vi } from "vitest";
import { MAX_INSERT, handleBridge, panelDocument, type BridgeHost } from "./panelBridge";

function host(over: Partial<BridgeHost> = {}): BridgeHost {
  return {
    theme: () => ({ dark: false, tokens: { "--oh-accent": "#0a7" } }),
    workspace: () => "/Users/me/code",
    insertText: vi.fn(),
    callTool: vi.fn(async () => ({ ok: true, output: "12:00", needsApproval: false, tool: "p-s__now" })),
    confirm: vi.fn(async () => true),
    ...over,
  };
}

describe("panel bridge", () => {
  it("puts the policy, theme and bridge first in the page", () => {
    const doc = panelDocument("<html><head><title>x</title></head><body>hi</body></html>", { dark: true, tokens: { "--oh-label": "#fff" } });
    const head = doc.slice(0, doc.indexOf("<title>"));
    expect(head).toContain("connect-src 'none'");
    expect(head).toContain("--oh-label:#fff");
    expect(head).toContain("color-scheme:dark");
    expect(head).toContain("window.openharness");
    expect(panelDocument("<p>bare</p>", { dark: false, tokens: {} })).toMatch(/^<head><meta/);
  });

  it("answers theme and workspace, and checks insertText", async () => {
    const h = host();
    expect(await handleBridge({ method: "workspace" }, h)).toBe("/Users/me/code");
    expect(await handleBridge({ method: "theme" }, h)).toEqual({ dark: false, tokens: { "--oh-accent": "#0a7" } });
    await handleBridge({ method: "insertText", params: { text: "hello" } }, h);
    expect(h.insertText).toHaveBeenCalledWith("hello");
    await expect(handleBridge({ method: "insertText", params: { text: "x".repeat(MAX_INSERT + 1) } }, h)).rejects.toThrow(/at most/);
    await expect(handleBridge({ method: "insertText", params: {} }, h)).rejects.toThrow(/needs text/);
    await expect(handleBridge({ method: "readFile", params: { path: "/etc/passwd" } }, h)).rejects.toThrow(/no readFile/);
  });

  it("calls tools, asking first when the tool is set to Ask", async () => {
    const h = host();
    expect(await handleBridge({ method: "callTool", params: { name: "now", args: {} } }, h)).toEqual({ ok: true, output: "12:00" });
    expect(h.confirm).not.toHaveBeenCalled();

    const calls: boolean[] = [];
    const ask = host({
      callTool: async (_n, _a, approved) => {
        calls.push(approved);
        return approved ? { ok: true, output: "done", needsApproval: false, tool: "p-s__now" } : { ok: false, output: "", needsApproval: true, tool: "p-s__now" };
      },
    });
    expect(await handleBridge({ method: "callTool", params: { name: "now" } }, ask)).toEqual({ ok: true, output: "done" });
    expect(calls).toEqual([false, true]);
    expect(ask.confirm).toHaveBeenCalledWith("p-s__now", {});

    const no = host({ confirm: async () => false, callTool: async () => ({ ok: false, output: "", needsApproval: true, tool: "t" }) });
    expect(await handleBridge({ method: "callTool", params: { name: "now" } }, no)).toEqual({ ok: false, output: "You declined this call." });

    await expect(handleBridge({ method: "callTool", params: { name: "../../x y" } }, h)).rejects.toThrow(/tool name/);
    await expect(handleBridge({ method: "callTool", params: { name: "now", args: [1] } }, h)).rejects.toThrow(/object/);
  });
});
