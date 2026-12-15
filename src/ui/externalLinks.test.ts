import { afterEach, describe, expect, it, vi } from "vitest";
import { externalHref, installExternalLinks } from "./externalLinks";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn(() => Promise.resolve()) }));

const BASE = "tauri://localhost/index.html";

describe("externalHref", () => {
  it("sends web and mail links out", () => {
    expect(externalHref("http://localhost:3002", BASE)).toBe("http://localhost:3002/");
    expect(externalHref("https://example.com/a", BASE)).toBe("https://example.com/a");
    expect(externalHref("mailto:a@b.c", BASE)).toBe("mailto:a@b.c");
  });

  it("keeps the app's own links", () => {
    expect(externalHref("#settings", BASE)).toBeNull();
    expect(externalHref("/page", BASE)).toBeNull();
    expect(externalHref("http://localhost:1420/x", "http://localhost:1420/")).toBeNull();
    expect(externalHref("javascript:void 0", BASE)).toBeNull();
    expect(externalHref(null, BASE)).toBeNull();
  });
});

describe("installExternalLinks", () => {
  let undo: (() => void) | undefined;
  afterEach(() => {
    undo?.();
    document.body.innerHTML = "";
  });

  it("opens a clicked external link in the browser and keeps the page", () => {
    const open = vi.fn(() => Promise.resolve());
    undo = installExternalLinks(open);
    document.body.innerHTML = `<a href="http://localhost:3002/"><span>app</span></a>`;
    const ev = new MouseEvent("click", { bubbles: true, cancelable: true });
    document.querySelector("span")!.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(true);
    expect(open).toHaveBeenCalledWith("http://localhost:3002/");
  });

  it("leaves in-app links alone", () => {
    const open = vi.fn(() => Promise.resolve());
    undo = installExternalLinks(open);
    document.body.innerHTML = `<a href="#x">x</a>`;
    const ev = new MouseEvent("click", { bubbles: true, cancelable: true });
    document.querySelector("a")!.dispatchEvent(ev);
    expect(ev.defaultPrevented).toBe(false);
    expect(open).not.toHaveBeenCalled();
  });

  it("routes window.open to the browser", () => {
    const open = vi.fn(() => Promise.resolve());
    undo = installExternalLinks(open);
    expect(window.open("https://example.com")).toBeNull();
    expect(open).toHaveBeenCalledWith("https://example.com/");
  });
});
