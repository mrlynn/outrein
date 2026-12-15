import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { APPEARANCE_KEY, appearance, initialScheme, onAppearanceChange, setAppearance } from "./theme";

function mockSystemDark(dark: boolean) {
  vi.stubGlobal("matchMedia", (query: string) => ({ matches: dark && query.includes("dark"), media: query }));
}

describe("Appearance setting", () => {
  beforeEach(() => {
    localStorage.clear();
    window.history.replaceState(null, "", "/");
  });
  afterEach(() => vi.unstubAllGlobals());

  it("defaults to following macOS", () => {
    mockSystemDark(true);
    expect(appearance()).toBe("system");
    expect(initialScheme()).toBe("dark");
    mockSystemDark(false);
    expect(initialScheme()).toBe("light");
  });

  it("a chosen appearance wins over macOS", () => {
    mockSystemDark(true);
    setAppearance("light");
    expect(localStorage.getItem(APPEARANCE_KEY)).toBe("light");
    expect(initialScheme()).toBe("light");
  });

  it("System clears the stored choice", () => {
    setAppearance("dark");
    setAppearance("system");
    expect(localStorage.getItem(APPEARANCE_KEY)).toBeNull();
    expect(appearance()).toBe("system");
  });

  it("ignores a stored value it does not know", () => {
    localStorage.setItem(APPEARANCE_KEY, "sepia");
    expect(appearance()).toBe("system");
  });

  it("?scheme= still overrides everything, for the preview", () => {
    setAppearance("light");
    window.history.replaceState(null, "", "/?scheme=dark");
    expect(initialScheme()).toBe("dark");
  });

  it("tells listeners when it changes", () => {
    const seen: string[] = [];
    const stop = onAppearanceChange(() => seen.push(appearance()));
    setAppearance("dark");
    setAppearance("system");
    stop();
    setAppearance("light");
    expect(seen).toEqual(["dark", "system"]);
  });
});
