import { afterEach, describe, expect, it, vi } from "vitest";
import type { LlamaModel } from "../api";
import { engineDownload, startWholeModel } from "./engineDownload";

const REQUEST = { name: "q-no-ple", repo: "o/q", files: ["q-no-ple.gguf"] };
const TABLE = { name: "table", repo: "u/q", files: ["engram/table.gguf_file"], forModel: "q-no-ple" };
const model = (missingTable: LlamaModel["missingTable"]) => async () => ({ models: [{ name: "q-no-ple", size: 1, path: "/m", missingTable }] });

afterEach(() => engineDownload.reset());

describe("startWholeModel", () => {
  it("fetches the lookup table a model was published without", async () => {
    const fetch = vi.fn(async () => "q-no-ple");
    await startWholeModel(REQUEST, "Q", { fetch, status: model({ request: TABLE, sizeBytes: 5 }) });
    expect(fetch.mock.calls.map((c) => (c as unknown[])[0])).toEqual([REQUEST, TABLE]);
    expect(engineDownload.ended()).toMatchObject({ state: "ready", name: "q-no-ple" });
  });

  it("stops at the model when it is complete, or the table is unknown", async () => {
    const fetch = vi.fn(async () => "q-no-ple");
    await startWholeModel(REQUEST, "Q", { fetch, status: model(null) });
    await startWholeModel(REQUEST, "Q", { fetch, status: model({ request: null, sizeBytes: null }) });
    expect(fetch).toHaveBeenCalledTimes(2);
  });
});
