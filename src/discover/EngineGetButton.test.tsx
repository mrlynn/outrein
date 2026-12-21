import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { api, type EngineDownloadEvent } from "../api";
import { EngineGetButton } from "./EngineGetButton";

vi.mock("../api", async (original) => {
  const mod = await original<typeof import("../api")>();
  return { ...mod, api: { ...mod.api, engineDownload: vi.fn(), engineCancelDownload: vi.fn(), engineStatus: vi.fn() } };
});

const files = [
  { filename: "m-Q4_K_M.gguf", size: 4e9, quant: "Q4_K_M" },
  { filename: "mmproj-f16.gguf", size: 1e9, quant: "F16" },
];

describe("EngineGetButton", () => {
  it("downloads the file and its vision projector into the engine", async () => {
    let send: (e: EngineDownloadEvent) => void = () => {};
    let done: (n: string) => void = () => {};
    vi.mocked(api.engineDownload).mockImplementation((_r, onEvent) => {
      send = onEvent;
      return new Promise((resolve) => (done = resolve));
    });
    render(<EngineGetButton repo="o/m-GGUF" file={files[0]} all={files} engineAvailable />);
    await userEvent.click(screen.getByRole("button", { name: "Download m-Q4_K_M to the built-in engine" }));
    expect(api.engineDownload).toHaveBeenCalledWith(
      { name: "m-Q4_K_M", repo: "o/m-GGUF", files: ["m-Q4_K_M.gguf", "mmproj-f16.gguf"] },
      expect.any(Function),
    );
    send({ event: "progress", data: { file: "m-Q4_K_M.gguf", done: 2.5e9, total: 5e9, bytesPerSec: 1 } });
    expect((await screen.findByRole("progressbar")).getAttribute("aria-valuenow")).toBe("50");
    done("m-Q4_K_M");
    await waitFor(() => expect(screen.getByRole("button", { name: /to the built-in engine/ }).textContent).toBe("In Built-in"));
  });

  it("shows nothing without the engine, or for a projector alone", () => {
    const { container } = render(<EngineGetButton repo="o/m" file={files[0]} all={files} engineAvailable={false} />);
    expect(container.textContent).toBe("");
    render(<EngineGetButton repo="o/m" file={files[1]} all={files} engineAvailable />);
    expect(screen.queryByRole("button")).toBeNull();
  });
});
