import { fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RoostAlwaysAllow } from "./RoostAlwaysAllow";

const roostRemembered = vi.fn();
const roostForget = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return { ...real, api: { ...real.api, roostRemembered: () => roostRemembered(), roostForget: (id: string) => roostForget(id) } };
});

const RULE = { id: "r1", command: "npm test", scope: "project", project: "/g/garden", at: 1_000 };

describe("RoostAlwaysAllow", () => {
  beforeEach(() => {
    roostRemembered.mockReset().mockResolvedValue([RULE]);
    roostForget.mockReset();
  });

  it("keeps a rule listed and says why when it can't be removed", async () => {
    roostForget.mockRejectedValue("Not removed, so Claude Code may still run this without asking.");
    render(<RoostAlwaysAllow />);
    fireEvent.click(await screen.findByRole("button", { name: "Remove" }));
    expect(await screen.findByText(/^Not removed/)).toBeTruthy();
    expect(screen.getByText("npm test")).toBeTruthy();
  });

  it("takes a removed rule off the list", async () => {
    roostForget.mockResolvedValue(undefined);
    render(<RoostAlwaysAllow />);
    const remove = await screen.findByRole("button", { name: "Remove" });
    roostRemembered.mockResolvedValue([]);
    fireEvent.click(remove);
    await vi.waitFor(() => expect(screen.queryByText("npm test")).toBeNull());
    expect(roostForget).toHaveBeenCalledWith("r1");
  });
});
