import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { EngineModel, ImageEngineStatus, ImageGenSettings } from "../api";

const installImageModel = vi.fn();
const deleteImageModel = vi.fn();
const imageEngineStatus = vi.fn();
vi.mock("@tauri-apps/plugin-opener", () => ({ revealItemInDir: vi.fn(async () => {}) }));
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      installImageModel: (...args: unknown[]) => installImageModel(...args),
      deleteImageModel: (...args: unknown[]) => deleteImageModel(...args),
      imageEngineStatus: (...args: unknown[]) => imageEngineStatus(...args),
    },
  };
});

const { ImageEngineSection, builtinReady, timeLeft } = await import("./ImageEngineSection");
const { IMAGE_GEN_DEFAULTS, offeredTools } = await import("./ImageGenSection");

function model(id: string, extra: Partial<EngineModel> = {}): EngineModel {
  return {
    id,
    name: "FLUX.2 Klein 4B",
    quant: id.split("-").pop() ?? "q4",
    repo: `mflux-community/${id}`,
    family: "flux2-klein-4b",
    create: true,
    edit: true,
    downloadGb: 4.62,
    minRamGb: 16,
    license: "apache-2.0",
    commercial: true,
    steps: 4,
    blurb: "Fast.",
    installed: false,
    partialBytes: 0,
    needBytes: 8e9,
    recommended: false,
    ...extra,
  };
}

function status(extra: Partial<ImageEngineStatus> = {}): ImageEngineStatus {
  return {
    unsupported: null,
    installed: true,
    ramBytes: 24e9,
    freeBytes: 300e9,
    sideCap: 1024,
    models: [
      model("flux2-klein-4b-q4", { installed: true, recommended: true }),
      model("flux2-klein-9b-q4", { name: "FLUX.2 Klein 9B", commercial: false, license: "other", minRamGb: 32 }),
    ],
    process: { running: false, busy: false, loaded: null, lastError: null },
    root: "/engine",
    logPath: "/engine/logs/engine.log",
    ...extra,
  };
}

const builtin: ImageGenSettings = { ...IMAGE_GEN_DEFAULTS, provider: "builtin", engineModel: "flux2-klein-4b-q4" };

describe("Built-in image engine", () => {
  it("explains why an Intel Mac can't run it", () => {
    render(
      <ImageEngineSection
        settings={builtin}
        update={() => {}}
        onSaved={() => {}}
        fixture={status({ unsupported: "The built-in image engine needs an Apple-silicon Mac (M1 or later)." })}
      />,
    );
    expect(screen.getByText("Not available on this Mac")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Set up" })).toBeNull();
  });

  it("sets up the engine and the recommended model in one press", async () => {
    const user = userEvent.setup();
    const onSaved = vi.fn();
    installImageModel.mockImplementation(async (_id, _def, onEvent) => {
      onEvent({ event: "step", data: { label: "Installing Python", done: null, total: null, bytesPerSec: null } });
      return builtin;
    });
    imageEngineStatus.mockResolvedValue(status());
    const fresh = status({
      installed: false,
      models: [model("flux2-klein-4b-q3"), model("flux2-klein-4b-q4", { recommended: true })],
    });
    render(<ImageEngineSection settings={{ ...builtin, engineModel: "" }} update={() => {}} onSaved={onSaved} fixture={fresh} />);
    expect(screen.getByText(/FLUX.2 Klein 4B q4 \(4.6 GB\), which suits a Mac with 24 GB/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Set up" }));
    expect(installImageModel).toHaveBeenCalledWith("flux2-klein-4b-q4", true, expect.any(Function));
    expect(onSaved).toHaveBeenCalledWith(builtin);
  });

  it("offers Resume when a download was interrupted", () => {
    const fresh = status({ installed: true, models: [model("flux2-klein-4b-q4", { recommended: true, partialBytes: 2e9 })] });
    render(<ImageEngineSection settings={builtin} update={() => {}} onSaved={() => {}} fixture={fresh} />);
    expect(screen.getByRole("button", { name: "Resume setup" })).toBeTruthy();
  });

  it("shows progress with size and time left", () => {
    render(
      <ImageEngineSection
        settings={builtin}
        update={() => {}}
        onSaved={() => {}}
        fixture={status({ installed: false })}
        progressFixture={{ label: "Downloading FLUX.2 Klein 4B q4", done: 3.1e9, total: 4.62e9, bytesPerSec: 6.2e6 }}
      />,
    );
    expect(screen.getByRole("status").textContent).toContain("3.1 GB of 4.6 GB · 4 min left");
    expect(timeLeft(0, 1e9, null)).toBeNull();
    expect(timeLeft(0, 1e6, 1e6)).toBe("less than a minute left");
  });

  it("asks for the license before a non-commercial download, and confirms deletes", async () => {
    const user = userEvent.setup();
    deleteImageModel.mockResolvedValue({ ...builtin, engineModel: "" });
    imageEngineStatus.mockResolvedValue(status());
    const onSaved = vi.fn();
    render(<ImageEngineSection settings={builtin} update={() => {}} onSaved={onSaved} fixture={status()} />);
    expect(screen.getByText("Ready · FLUX.2 Klein 4B q4")).toBeTruthy();
    const nine = within(screen.getByTestId("engine-model-flux2-klein-9b-q4"));
    expect(nine.getByText("Needs 32 GB memory")).toBeTruthy();
    const download = nine.getByRole("button", { name: "Download" }) as HTMLButtonElement;
    expect(download.disabled).toBe(true);
    await user.click(nine.getByRole("checkbox"));
    expect(download.disabled).toBe(false);

    const four = within(screen.getByTestId("engine-model-flux2-klein-4b-q4"));
    await user.click(four.getByRole("button", { name: "Delete" }));
    expect(screen.getByText(/Frees about 4.6 GB/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect(deleteImageModel).toHaveBeenCalledWith("flux2-klein-4b-q4");
    expect(onSaved).toHaveBeenCalledWith({ ...builtin, engineModel: "" });
  });

  it("offers image_generate only once the model is installed, and image_edit when it can edit", () => {
    expect(offeredTools(builtin, status())).toEqual(["image_generate", "image_edit"]);
    const createOnly = status({
      models: [model("z-image-turbo-q4", { installed: true, edit: false, family: "z-image-turbo" })],
    });
    expect(offeredTools({ ...builtin, engineModel: "z-image-turbo-q4" }, createOnly)).toEqual(["image_generate"]);
    expect(offeredTools(builtin, status({ installed: false }))).toEqual([]);
    expect(offeredTools({ ...builtin, engineModel: "flux2-klein-9b-q4" }, status())).toEqual([]);
    expect(offeredTools(builtin, null)).toEqual([]);
    expect(builtinReady(builtin, status({ unsupported: "Intel" }))).toBe(false);
  });

  it("falls back to a smaller model when the disk is short, and refuses when nothing fits", async () => {
    const user = userEvent.setup();
    installImageModel.mockResolvedValue(builtin);
    imageEngineStatus.mockResolvedValue(status());
    const disk = (free: number) =>
      status({
        installed: false,
        ramBytes: 52e9,
        freeBytes: free,
        models: [
          model("flux2-klein-4b-q8", { recommended: true, downloadGb: 8.57, minRamGb: 36, needBytes: 12.6e9 }),
          model("flux2-klein-4b-q4", { downloadGb: 4.62, needBytes: 8.1e9 }),
          model("flux2-klein-4b-q3", { downloadGb: 3.63, minRamGb: 8, needBytes: 7e9 }),
        ],
      });
    const { unmount } = render(<ImageEngineSection settings={builtin} update={() => {}} onSaved={() => {}} fixture={disk(9e9)} />);
    expect(screen.getByText(/FLUX.2 Klein 4B q4 \(4.6 GB\), a smaller version than the q8/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Set up" }));
    expect(installImageModel).toHaveBeenLastCalledWith("flux2-klein-4b-q4", true, expect.any(Function));
    unmount();

    render(<ImageEngineSection settings={builtin} update={() => {}} onSaved={() => {}} fixture={disk(4.9e9)} />);
    expect(screen.getByRole("alert").textContent).toContain("needs about 12.6 GB free (7.0 GB with the smallest model)");
    expect(screen.getByRole("alert").textContent).toContain("this disk has 4.9 GB");
    expect(screen.queryByRole("button", { name: "Set up" })).toBeNull();
    expect(screen.getByRole("button", { name: "Check again" })).toBeTruthy();
  });
});
