import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

const setWebSearch = vi.fn();
const testWebSearch = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      setWebSearch: (...args: unknown[]) => setWebSearch(...args),
      testWebSearch: (...args: unknown[]) => testWebSearch(...args),
    },
  };
});

const { WebSearchSection } = await import("./WebSearchSection");

describe("Web search settings", () => {
  it("sets up SearXNG, tests it and saves", async () => {
    const user = userEvent.setup();
    const saved = { provider: "searxng", url: "http://localhost:8080", apiKey: "", results: 5 };
    setWebSearch.mockResolvedValue(saved);
    testWebSearch.mockResolvedValue([{ title: "Ollama", url: "https://ollama.com", snippet: "Run models" }]);
    const onSaved = vi.fn();
    render(<WebSearchSection fixture={{ provider: "off", url: "", apiKey: "", results: 5 }} onSaved={onSaved} />);
    expect(screen.queryByRole("button", { name: "Test" })).toBeNull();

    await user.click(screen.getByRole("combobox", { name: "Search provider" }));
    await user.click(screen.getByRole("option", { name: "SearXNG" }));
    expect((screen.getByRole("button", { name: "Test" }) as HTMLButtonElement).disabled).toBe(true);
    await user.type(screen.getByRole("textbox", { name: "SearXNG address" }), "http://localhost:8080");
    await user.click(screen.getByRole("button", { name: "Test" }));
    expect(testWebSearch).toHaveBeenCalledWith(saved, "open weight models");
    expect(screen.getByText("https://ollama.com")).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(setWebSearch).toHaveBeenCalledWith(saved);
    expect(onSaved).toHaveBeenCalled();
  });
});

it("uses a backend Tavily key without sending it through settings", async () => {
  const user = userEvent.setup();
  const settings = { provider: "tavily" as const, url: "", apiKey: "", results: 5, tavilyKeyAvailable: true };
  testWebSearch.mockResolvedValue([{ title: "Release notes", url: "https://example.org", snippet: "A release" }]);
  render(<WebSearchSection fixture={settings} />);
  expect(screen.getByText("Backend key available. Leave blank to use it.")).toBeTruthy();
  expect((screen.getByLabelText("API key") as HTMLInputElement).value).toBe("");
  expect((screen.getByRole("button", { name: "Test" }) as HTMLButtonElement).disabled).toBe(false);
  await user.click(screen.getByRole("button", { name: "Test" }));
  expect(testWebSearch).toHaveBeenLastCalledWith(settings, "open weight models");
  expect(await screen.findByText("Release notes")).toBeTruthy();
});
