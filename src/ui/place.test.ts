import { beforeEach, describe, expect, it } from "vitest";
import type { ModelEntry } from "../api";
import { chatModels, firstAtHome, nameAndPlace, placeLabel, rememberPlaces, whereItRan, worksAlone } from "./place";

const model = (key: string, backendName: string, place: ModelEntry["place"]) =>
  ({ key, name: key.split("::")[1], backendId: key.split("::")[0], backendName, place }) as ModelEntry;

const here = model("engine::small", "Built-in", "thisMac");
const studio = model("studio::mid", "Studio", "network");
const far = model("router::big", "Router", "cloud");

beforeEach(() => localStorage.clear());

it("offers only models that can chat", () => {
  const bge = { ...model("engine::bge-small", "Built-in", "thisMac"), capabilities: { chat: false } } as ModelEntry;
  const unsure = { ...studio, capabilities: { chat: null } } as unknown as ModelEntry;
  expect(chatModels([here, bge, unsure])).toEqual([here, unsure]);
});

it("leaves out what unattended work refuses", () => {
  expect(worksAlone([here, studio, { ...far, unattended: false }])).toEqual([here, studio]);
});

describe("where a model runs", () => {
  it("is still known once the server is gone", () => {
    rememberPlaces([here, studio, far]);
    rememberPlaces([here]);
    expect(whereItRan("engine::small")).toBe("This Mac");
    expect(nameAndPlace("engine::small")).toBe("small");
    expect(nameAndPlace("studio::mid")).toBe("mid · Studio");
    expect(nameAndPlace("router::big")).toBe("big · Router, in the cloud");
    expect(whereItRan("never::seen")).toBeNull();
  });

  it("knows Ollama's cloud models by name", () => {
    rememberPlaces([model("ollama::glm-5:cloud", "Ollama", "cloud"), model("ollama::qwen", "Ollama", "thisMac")]);
    expect(whereItRan("ollama::qwen")).toBe("This Mac");
    expect(whereItRan("gpt-oss:120b-cloud")).toBe("Ollama, in the cloud");
  });

  it("is said only when it isn't this Mac", () => {
    expect([here, studio, far].map(placeLabel)).toEqual([null, "On your network", "Cloud"]);
  });

  it("is never the cloud by default", () => {
    expect(firstAtHome([far, studio, here])).toBe("studio::mid");
    expect(firstAtHome([far])).toBe("");
  });
});
