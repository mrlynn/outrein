import { beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api, type BackendConfig, type ModelList } from "../api";
import { BackendsSection } from "./BackendsSection";

vi.mock("../api", async (original) => {
  const mod = await original<typeof import("../api")>();
  return { ...mod, api: { ...mod.api, testBackend: vi.fn(), saveBackends: vi.fn() } };
});
const preset: BackendConfig = { id: "omlx", name: "OMLX", kind: "omlx", baseUrl: "http://localhost:8000/v1", apiKey: null, enabled: false, builtin: true };
const ready: ModelList = {
  models: [{ key: "omlx::text", name: "text", backendId: "omlx", backendName: "OMLX", size: 0, parameterSize: null, quantization: null, loaded: false, sizeVram: null, expiresAt: null, fit: null, family: null,
    capabilities: { chat: true, vision: false, tools: null, embeddings: false, modelType: "llm", contextLength: 40960 } }],
  unreachable: [], warnings: [],
};
function Editor({ start = preset, onEdit }: { start?: BackendConfig; onEdit?: (b: BackendConfig[]) => void }) {
  const [backends, setBackends] = useState([start]);
  return <BackendsSection backends={backends} onChange={(b) => { setBackends(b); onEdit?.(b); }} />;
}
beforeEach(() => vi.clearAllMocks());

describe("a server that isn't on this Mac", () => {
  it("is off limits to Auto until switched on, and again once its address changes", async () => {
    const user = userEvent.setup();
    render(<Editor />);
    const allow = () => screen.queryByRole("switch", { name: /Let Outrein use OMLX by itself/ }) as HTMLInputElement | null;
    expect(allow()).toBeNull();
    const url = screen.getByLabelText("URL");
    await user.clear(url);
    await user.type(url, "http://studio.local:8000/v1");
    expect(allow()?.checked).toBe(false);
    await user.click(allow()!);
    expect(allow()?.checked).toBe(true);
    await user.type(url, "2");
    expect(allow()?.checked).toBe(false);
  });
});

describe("a saved key", () => {
  it("is never shown, and can be forgotten", async () => {
    const user = userEvent.setup();
    const onEdit = vi.fn();
    render(<Editor start={{ ...preset, keyRef: "server.1" }} onEdit={onEdit} />);
    const key = screen.getByLabelText("API key") as HTMLInputElement;
    expect([key.value, key.placeholder]).toEqual(["", "Saved"]);
    await user.click(screen.getByRole("button", { name: "Forget the key for OMLX" }));
    expect(onEdit).toHaveBeenLastCalledWith([expect.objectContaining({ apiKey: "", keyRef: null })]);
    expect(screen.queryByRole("button", { name: /Forget the key/ })).toBeNull();
  });
});

describe("OMLX backend setup", () => {
  it("tests edited credentials without saving or enabling the server", async () => {
    vi.mocked(api.testBackend).mockResolvedValue(ready);
    const user = userEvent.setup();
    render(<Editor />);
    const section = within(screen.getByRole("region", { name: "OMLX server" }));
    const key = section.getByLabelText("API key");
    expect(key.getAttribute("type")).toBe("password");
    await user.type(key, "local-test-key");
    await user.click(section.getByRole("button", { name: "Test OMLX connection" }));
    expect((await screen.findByRole("status")).textContent).toContain("40,960 token context");
    expect(api.testBackend).toHaveBeenCalledWith({ ...preset, apiKey: "local-test-key" });
    expect(api.saveBackends).not.toHaveBeenCalled();
    expect((section.getByRole("switch", { name: "Enable OMLX" }) as HTMLInputElement).checked).toBe(false);
  });

  it("discards a stale result after the credential changes", async () => {
    let resolve!: (result: ModelList) => void;
    vi.mocked(api.testBackend).mockImplementation(() => new Promise((r) => { resolve = r; }));
    const user = userEvent.setup();
    render(<Editor />);
    await user.click(screen.getByRole("button", { name: "Test OMLX connection" }));
    await user.type(screen.getByLabelText("API key"), "new-key");
    await act(async () => resolve(ready));
    expect(screen.queryByRole("status")).toBeNull();
    expect((screen.getByRole("button", { name: "Test OMLX connection" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("shows actionable authentication errors and a useful empty-catalog state", async () => {
    const user = userEvent.setup();
    vi.mocked(api.testBackend).mockResolvedValue({ models: [], unreachable: [{ backendName: "OMLX", error: "Authentication rejected. Enter the server's API key." }] });
    render(<Editor />);
    await user.click(screen.getByRole("button", { name: "Test OMLX connection" }));
    expect((await screen.findByRole("alert")).textContent).toContain("API key");
    vi.mocked(api.testBackend).mockResolvedValue({ models: [], unreachable: [] });
    await user.click(screen.getByRole("button", { name: "Test OMLX connection" }));
    expect((await screen.findByRole("status")).textContent).toContain("No chat models available");
  });

  it("keeps metadata failures explicit without claiming capabilities", async () => {
    const model = { ...ready.models[0], capabilities: undefined };
    vi.mocked(api.testBackend).mockResolvedValue({ models: [model], unreachable: [], warnings: ["OMLX capability details are unavailable."] });
    const user = userEvent.setup();
    render(<Editor />);
    await user.click(screen.getByRole("button", { name: "Test OMLX connection" }));
    const text = (await screen.findByRole("status")).textContent;
    expect(text).toContain("capabilities unknown");
    expect(text).toContain("context not reported");
    expect(text).toContain("capability details are unavailable");
  });
});
