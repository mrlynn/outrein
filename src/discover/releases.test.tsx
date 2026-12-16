import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";
import type { Release } from "../api";
import { ageGroup, groupReleases, inLens, releaseAge, unseenCount } from "./releases";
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
    ...extra,
  };
}

const ROWS = [
  rel("Qwen/Coder-30B", 1, { kinds: ["coding"], parameterLabel: "30B", fit: "tight" }),
  rel("someone/Tune-3B", 3, { community: true, fit: "fits" }),
  rel("google/Gemma-12B", 12, { kinds: ["vision"], fit: "spill" }),
  rel("ibm/Granite-8B", 45, {}),
];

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
    expect(ROWS.filter((r) => inLens(r, "fits")).map((r) => r.name)).toEqual(["Coder-30B", "Tune-3B"]);
  });

  it("counts nothing as unseen on a first run", () => {
    expect(unseenCount(ROWS, 0)).toBe(0);
    expect(unseenCount(ROWS, NOW - 4 * DAY)).toBe(2);
  });

  it("puts lab releases in the ticker ahead of quiet community ones", () => {
    expect(tickerPicks(ROWS).map((r) => r.name)).toEqual(["Coder-30B", "Gemma-12B", "Granite-8B"]);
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
    const feed = { releases: ROWS, fetchedAt: new Date(NOW).toISOString(), fromCache: false, failed: [], detectedVramGb: 24 };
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
