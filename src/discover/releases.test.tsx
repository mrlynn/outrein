import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import type { Release } from "../api";
import { ageGroup, cleanLabName, groupReleases, inLens, likeYours, releaseAge, shortModelName, unseenCount, weeklyNotice } from "./releases";
import { ReleaseTicker, tickerPicks } from "./ReleaseTicker";
import { ReleaseList } from "./ReleaseList";

const NOW = Date.parse("2026-12-16T12:00:00Z");
const DAY = 24 * 60 * 60 * 1000;

function rel(repo: string, daysAgo: number, extra: Partial<Release> = {}): Release {
  const [publisher, name] = repo.split("/");
  return {
    id: `hf:${repo}`,
    repo,
    publisher,
    name,
    releasedAt: new Date(NOW - daysAgo * DAY).toISOString(),
    kinds: [],
    parameterLabel: null,
    estimateBytes: null,
    fit: null,
    downloads: null,
    likes: null,
    trending: false,
    community: false,
    license: null,
    source: "huggingface",
    summary: null,
    pullName: null,
    sizes: [],
    url: `https://huggingface.co/${repo}`,
    flags: [],
    formats: ["gguf"],
    formatsChecked: true,
    tooBig: false,
    featured: false,
    score: 0,
    vetting: null,
    ...extra,
  };
}

const ROWS = [
  rel("Qwen/Coder-30B", 1, { kinds: ["coding"], parameterLabel: "30B", fit: "tight", featured: true, score: 60 }),
  rel("someone/Tune-3B", 3, { community: true, fit: "fits" }),
  rel("google/Gemma-12B", 12, { kinds: ["vision"], fit: "fits", featured: true, score: 70 }),
  rel("ibm/Granite-8B", 45, {}),
];

const HUGE = rel("dealignai/DeepSeek-V4.1-Flash-UNCENSORED", 1, {
  community: true,
  trending: true,
  parameterLabel: "763B",
  estimateBytes: 420e9,
  fit: "spill",
  flags: ["uncensored"],
  tooBig: true,
  score: 90,
  vetting: "Too big for this Mac: about 411 GB at Q4_K_M with cache, and 24 GB is free for models.",
});

describe("release helpers", () => {
  it("says how old a release is", () => {
    expect(releaseAge(new Date(NOW - 2 * 60 * 60 * 1000).toISOString(), NOW)).toBe("today");
    expect(releaseAge(new Date(NOW - DAY - 1000).toISOString(), NOW)).toBe("yesterday");
    expect(releaseAge(new Date(NOW - 5 * DAY).toISOString(), NOW)).toBe("5 days ago");
    expect(releaseAge(new Date(NOW - 21 * DAY).toISOString(), NOW)).toBe("3 weeks ago");
  });

  it("groups by age in order", () => {
    expect(groupReleases(ROWS, NOW).map((g) => [g.group, g.rows.length])).toEqual([
      ["This week", 2],
      ["Earlier this month", 1],
      ["Older", 1],
    ]);
    expect(ageGroup(ROWS[3].releasedAt, NOW)).toBe("Older");
  });

  it("filters by lens", () => {
    expect(ROWS.filter((r) => inLens(r, "coding")).map((r) => r.name)).toEqual(["Coder-30B"]);
    expect(ROWS.filter((r) => inLens(r, "fits")).map((r) => r.name)).toEqual(["Coder-30B", "Tune-3B", "Gemma-12B"]);
  });

  it("keeps models too big for this Mac under their own lens only", () => {
    const rows = [...ROWS, HUGE];
    expect(rows.filter((r) => inLens(r, "all")).map((r) => r.name)).not.toContain(HUGE.name);
    expect(rows.filter((r) => inLens(r, "too-big")).map((r) => r.name)).toEqual([HUGE.name]);
  });

  it("counts nothing as unseen on a first run", () => {
    expect(unseenCount(ROWS, 0)).toBe(0);
    expect(unseenCount(ROWS, NOW - 4 * DAY)).toBe(2);
  });

  it("features only picks, best score first", () => {
    expect(tickerPicks(ROWS).map((r) => r.name)).toEqual(["Gemma-12B", "Coder-30B"]);
  });

  it("never features a model too big for this Mac, even a trending one", () => {
    expect(tickerPicks([HUGE, { ...HUGE, featured: true }])).toEqual([]);
  });
});

describe("ReleaseTicker", () => {
  it("steps through releases and opens one", () => {
    const onOpen = vi.fn();
    render(<ReleaseTicker releases={ROWS.slice(0, 2)} unseen={2} onOpen={onOpen} onSeeAll={() => {}} now={NOW} />);
    expect(screen.getByText("2 since you last looked")).toBeTruthy();
    expect(screen.getByText("Coder-30B")).toBeTruthy();
    fireEvent.click(screen.getByLabelText("Next release"));
    fireEvent.click(screen.getByText("Tune-3B"));
    expect(onOpen).toHaveBeenCalledWith(ROWS[1]);
  });
});

describe("ReleaseList", () => {
  it("marks new rows and narrows by lens and query", () => {
    const feed = { releases: ROWS, fetchedAt: new Date(NOW).toISOString(), fromCache: false, failed: [], detectedVramGb: 24, vetBudgetGb: 24, vetBudgetTypical: false };
    const { rerender } = render(
      <ReleaseList feed={feed} error={null} loading={false} since={NOW - 2 * DAY} onOpen={() => {}} onRefresh={() => {}} now={NOW} />,
    );
    expect(screen.getAllByText("New")).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Coding" }));
    expect(screen.queryByText("Tune-3B")).toBeNull();
    expect(screen.getByText("Coder-30B")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "All" }));
    rerender(
      <ReleaseList feed={feed} error={null} loading={false} since={0} onOpen={() => {}} onRefresh={() => {}} now={NOW} query="gemma" />,
    );
    expect(screen.getByText("Gemma-12B")).toBeTruthy();
    expect(screen.queryByText("Coder-30B")).toBeNull();
  });
});

describe("too big for this Mac", () => {
  it("hides huge models from All and lists them, with the reason, under their lens", () => {
    const feed = { releases: [...ROWS, HUGE], fetchedAt: new Date(NOW).toISOString(), fromCache: false, failed: [], detectedVramGb: 24, vetBudgetGb: 24, vetBudgetTypical: false };
    render(<ReleaseList feed={feed} error={null} loading={false} since={0} onOpen={() => {}} onRefresh={() => {}} now={NOW} />);
    expect(screen.queryByText(HUGE.name)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Too big for this Mac (1)" }));
    expect(screen.getByText(HUGE.name)).toBeTruthy();
    expect(screen.getByText(HUGE.vetting!)).toBeTruthy();
    expect(screen.queryByText("Coder-30B")).toBeNull();
  });
});

describe("like yours", () => {
  it("reads a short name from a model key", () => {
    expect(shortModelName("ollama::qwen4-coder:30b")).toBe("qwen4-coder");
    expect(shortModelName("ollama::hf.co/unsloth/Qwen4-Coder-30B-GGUF:Q4_K_M")).toBe("Qwen4-Coder-30B");
  });

  it("matches the same family and, for a coder, any coding model", () => {
    const lens = likeYours("ollama::qwen4-coder:30b")!;
    expect(lens.label).toBe("Like qwen4-coder");
    const rows = [...ROWS, rel("Qwen/Qwen4-8B", 2)];
    expect(rows.filter(lens.test).map((r) => r.name)).toEqual(["Coder-30B", "Qwen4-8B"]);
  });

  it("knows nothing about an unknown, non-coding model", () => {
    expect(likeYours("ollama::mystery:7b")).toBeNull();
    expect(likeYours(undefined)).toBeNull();
  });

  it("starts the list on the lens when a model is in use", () => {
    const feed = { releases: ROWS, fetchedAt: new Date(NOW).toISOString(), fromCache: false, failed: [], detectedVramGb: 24, vetBudgetGb: 24, vetBudgetTypical: false };
    render(
      <ReleaseList feed={feed} error={null} loading={false} since={0} onOpen={() => {}} onRefresh={() => {}} now={NOW} currentModel="ollama::gemma3:12b" />,
    );
    expect(screen.getByRole("button", { name: "Like gemma3" }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByText("Gemma-12B")).toBeTruthy();
    expect(screen.queryByText("Coder-30B")).toBeNull();
  });
});

describe("weekly notice", () => {
  it("names new coding models once a week", () => {
    const n = weeklyNotice(ROWS, NOW, 0);
    expect(n).toEqual({ title: "1 new coding model this week", body: "Coder-30B. Open Models › New releases to try one." });
    expect(weeklyNotice(ROWS, NOW, NOW - 2 * DAY)).toBeNull();
  });

  it("counts models like yours too, and says nothing when nothing is new", () => {
    expect(weeklyNotice(ROWS, NOW, 0, "ollama::gemma3:12b")?.title).toBe("1 new coding model this week");
    const rows = [...ROWS, rel("google/Gemma-5-4B", 2)];
    expect(weeklyNotice(rows, NOW, 0, "ollama::gemma3:12b")?.title).toBe("2 new open models this week");
    expect(weeklyNotice([], NOW, 0)).toBeNull();
  });
});

describe("more sources", () => {
  it("cleans lab names and links", () => {
    expect(cleanLabName(" https://huggingface.co/ServiceNow-AI/ ")).toBe("ServiceNow-AI");
    expect(cleanLabName("Qwen/Qwen4-8B")).toBe("Qwen");
    expect(cleanLabName("not a lab!")).toBeNull();
  });

  it("opens an Ollama library row in place with a pull button per size", () => {
    const ollama = rel("ollama/qwen4-coder", 1, {
      publisher: "Ollama library",
      name: "qwen4-coder",
      source: "ollama",
      pullName: "qwen4-coder",
      sizes: ["8b", "30b"],
      summary: "Qwen's newest coding model.",
      url: "https://ollama.com/library/qwen4-coder",
    });
    const onOpen = vi.fn();
    const feed = { releases: [ollama, ROWS[0]], fetchedAt: new Date(NOW).toISOString(), fromCache: false, failed: [], detectedVramGb: 24, vetBudgetGb: 24, vetBudgetTypical: false };
    render(<ReleaseList feed={feed} error={null} loading={false} since={0} onOpen={onOpen} onRefresh={() => {}} now={NOW} />);
    expect(screen.getByText("Qwen's newest coding model.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Show qwen4-coder/ }));
    expect(onOpen).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: /Pull 8b/ })).toBeTruthy();
    expect(screen.getByRole("button", { name: /Pull 30b/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "On Ollama" }));
    expect(screen.queryByText("Coder-30B")).toBeNull();
  });
});
