import { cleanup, render, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Project } from "../api";
import { WIKI } from "../wiki/fixture";

const getWiki = vi.fn(() => Promise.resolve(WIKI));

vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      getWiki: (...a: unknown[]) => getWiki(...(a as [])),
    },
  };
});

const { ProjectView } = await import("./ProjectView");

afterEach(() => {
  cleanup();
  getWiki.mockClear();
});

const garden: Project = {
  id: "p1",
  name: "Garden",
  instructions: "",
  workspace: null,
  model: null,
  files: [],
  goal: "",
  starters: [],
  createdAt: "",
  updatedAt: "",
};

describe("Project wiki load", () => {
  it("loads the wiki once for the project page", async () => {
    render(
      <ProjectView
        project={garden}
        chats={[]}
        models={[]}
        briefFixture=""
        libraryFixture={[]}
        usageFixture={{ chats: [], models: [], days: [] }}
        onSave={async () => {}}
        onDelete={() => {}}
        onNewChat={() => {}}
        onOpenChat={() => {}}
        onChooseFolder={async () => null}
      />,
    );
    await waitFor(() => expect(getWiki).toHaveBeenCalled());
    expect(getWiki).toHaveBeenCalledTimes(1);
    expect(getWiki).toHaveBeenCalledWith("p1");
  });
});
