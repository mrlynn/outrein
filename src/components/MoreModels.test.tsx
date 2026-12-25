import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { ModelEntry } from "../api";
import { ASSISTANTS, TESTS } from "../assistants-fixture";
import { CLOUD_CATALOG, CLOUD_ENTRIES, CLOUD_SERVER } from "../ui/cloudFixture";

const settings = CLOUD_SERVER.hosted!;
const cloudChange = vi.fn(async () => {});
const cloudCatalog = vi.fn(async () => CLOUD_CATALOG);
const listBackends = vi.fn(async () => [{ ...CLOUD_SERVER, hosted: { ...settings, limit: 9 } }]);

vi.mock("../api", async (importOriginal) => {
  const real = await importOriginal<typeof import("../api")>();
  return { ...real, api: { ...real.api, cloudChange, cloudCatalog, listBackends, modelTests: async () => TESTS } };
});

const { MoreModelsProvider } = await import("./MoreModels");
const { ModelChoice } = await import("./ModelChoice");
const { ModelMenu } = await import("./ModelPill");

const wren = ASSISTANTS.find((a) => a.id === "wren")!;
const local = { key: "ollama::a", name: "a", backendName: "Ollama", size: 5e9, fit: "fits" } as ModelEntry;

const show = (server: typeof CLOUD_SERVER | null, model: string | null = null) => {
  const on = { onPick: vi.fn(), onAdded: vi.fn(async () => {}) };
  render(
    <MoreModelsProvider server={server} onAdded={on.onAdded}>
      <ModelChoice who={{ ...wren, model }} models={[local, ...CLOUD_ENTRIES]} onPick={on.onPick} onKit={() => {}} />
    </MoreModelsProvider>,
  );
  return on;
};

beforeEach(() => vi.clearAllMocks());

it("adds a model from the account to the lists and uses it", async () => {
  const { onPick, onAdded } = show(CLOUD_SERVER);
  await userEvent.click(await screen.findByRole("button", { name: "More from OpenRouter…" }));
  await userEvent.type(await screen.findByLabelText("Search by name or maker"), "example large");
  await userEvent.click(await screen.findByRole("button", { name: /Example Large.*\$3\.00 to read and \$15\.00 to write/ }));
  await waitFor(() => expect(onPick).toHaveBeenCalledWith("openrouter::example/large"));
  // Added to what is saved now, not to what the list was drawn from.
  expect(cloudChange).toHaveBeenCalledWith({ ...settings, limit: 9, models: [...settings.models, CLOUD_CATALOG[2]] });
  expect(onAdded).toHaveBeenCalledOnce();
});

it("just uses one that is in the lists already", async () => {
  const { onPick } = show(CLOUD_SERVER);
  await userEvent.click(await screen.findByRole("button", { name: "More from OpenRouter…" }));
  await userEvent.click(await screen.findByRole("button", { name: /GLM 5\.3 Flash.*In your lists/ }));
  await waitFor(() => expect(onPick).toHaveBeenCalledWith("openrouter::z-ai/glm-5.3-flash"));
  expect(cloudChange).not.toHaveBeenCalled();
});

it("says what a cloud model costs an assistant, before it is saved and before a test", async () => {
  show(CLOUD_SERVER, "openrouter::z-ai/glm-5.3");
  expect(await screen.findByText("OpenRouter, Cloud, $0.60 in, $2.20 out")).toBeTruthy();
  expect(screen.getByText("Every message to Wren is paid for, up to your $5.00 a month. Prices are for a million tokens.")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Test: z-ai/glm-5.3, about 6 cents" })).toBeTruthy();
  expect(screen.getByRole("button", { name: "Test: a" })).toBeTruthy();
});

it("offers nothing from the cloud to someone who connected no account", async () => {
  show(null);
  await screen.findByText("Not tested yet");
  expect(screen.queryByRole("button", { name: /More from/ })).toBeNull();
});

it("is in the chat's menu", async () => {
  const onPick = vi.fn();
  render(
    <MoreModelsProvider server={CLOUD_SERVER} onAdded={async () => {}}>
      <ModelMenu anchor={document.body} models={[local, ...CLOUD_ENTRIES]} value="ollama::a" onClose={() => {}} onPick={onPick} onRefresh={() => {}} />
    </MoreModelsProvider>,
  );
  expect(screen.getByText(/Cloud \$0\.075 in, \$0\.40 out/)).toBeTruthy();
  await userEvent.click(screen.getByRole("menuitem", { name: "More from OpenRouter…" }));
  expect(await screen.findByLabelText("Search by name or maker")).toBeTruthy();
});
