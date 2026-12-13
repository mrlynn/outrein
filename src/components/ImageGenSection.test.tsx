import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

const setImageGen = vi.fn();
const checkImageGen = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const mod = await importOriginal<typeof import("../api")>();
  return {
    ...mod,
    api: {
      ...mod.api,
      setImageGen: (...args: unknown[]) => setImageGen(...args),
      checkImageGen: (...args: unknown[]) => checkImageGen(...args),
    },
  };
});

const { ImageGenSection, IMAGE_GEN_DEFAULTS, offeredTools } = await import("./ImageGenSection");
const { ToolCallCard } = await import("./ToolCallCard");

describe("Image backend settings", () => {
  it("fills the usual address and says which tools the agent gets", async () => {
    const user = userEvent.setup();
    setImageGen.mockImplementation(async (s) => s);
    render(<ImageGenSection fixture={IMAGE_GEN_DEFAULTS} transformFixture />);
    await user.click(screen.getByRole("combobox", { name: "Image backend" }));
    await user.click(screen.getByRole("option", { name: "Draw Things" }));
    expect((screen.getByRole("textbox", { name: "Address" }) as HTMLInputElement).value).toBe("http://127.0.0.1:7860");
    expect(screen.getByText("Offers image_generate and image_edit.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(setImageGen).toHaveBeenCalledWith(expect.objectContaining({ provider: "drawthings", url: "http://127.0.0.1:7860" }));
    expect(screen.getByText("Saved. The agent gets image_generate and image_edit.")).toBeTruthy();
  });

  it("turns on review and picks a vision model", async () => {
    const user = userEvent.setup();
    setImageGen.mockImplementation(async (s) => s);
    render(
      <ImageGenSection
        fixture={{ ...IMAGE_GEN_DEFAULTS, provider: "drawthings", url: "http://127.0.0.1:7860" }}
        transformFixture
        modelsFixture={[
          {
            key: "ollama::gemma3:4b",
            name: "gemma3:4b",
            backendId: "ollama",
            backendName: "Ollama",
            size: 0,
            parameterSize: null,
            quantization: null,
            loaded: false,
          } as never,
        ]}
      />,
    );
    expect(screen.queryByRole("combobox", { name: "Review model" })).toBeNull();
    await user.click(screen.getByRole("switch", { name: /Review each image/ }));
    await user.click(screen.getByRole("combobox", { name: "Review model" }));
    await user.click(screen.getByRole("option", { name: /gemma3:4b/ }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(setImageGen).toHaveBeenCalledWith(expect.objectContaining({ review: true, reviewModel: "ollama::gemma3:4b", reviewRetries: 2 }));
  });

  it("warns about Ollama and shows what Check finds", async () => {
    const user = userEvent.setup();
    checkImageGen.mockRejectedValue("Ollama 0.40.19 at http://localhost:11434 cannot make images");
    render(
      <ImageGenSection
        fixture={{ ...IMAGE_GEN_DEFAULTS, provider: "openai", url: "http://localhost:11434", model: "x/z-image-turbo" }}
        transformFixture
        modelsFixture={[]}
      />,
    );
    expect(screen.getByText(/That looks like Ollama/)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Check" }));
    expect(screen.getByRole("status").textContent).toContain("cannot make images");
  });

  it("offers editing only where the backend can edit", () => {
    const base = { ...IMAGE_GEN_DEFAULTS, url: "http://x" };
    expect(offeredTools({ ...base, provider: "openai", model: "x/z-image-turbo" })).toEqual(["image_generate"]);
    expect(offeredTools({ ...base, provider: "openai" })).toEqual([]);
    expect(offeredTools({ ...base, provider: "comfyui", workflow: "{}", editWorkflow: "{}" })).toEqual(["image_generate", "image_edit"]);
  });

  it("shows a generated image under its tool call", () => {
    render(
      <ToolCallCard
        call={{ id: "c1", name: "image_generate", arguments: { prompt: "a fox" } }}
        result={{
          id: "t1",
          conversationId: "x",
          role: "tool",
          content: "Saved images/a-fox.png",
          model: null,
          createdAt: "",
          toolCalls: null,
          toolCallId: "c1",
          toolName: "image_generate",
          toolOk: true,
          images: ["iVBORw0KGgo="],
        }}
        awaitingApproval={false}
        running={false}
        onDecide={() => {}}
      />,
    );
    expect(screen.getByText("Make image")).toBeTruthy();
    const img = screen.getByRole("img", { name: "Image from image_generate" }) as HTMLImageElement;
    expect(img.src.startsWith("data:image/png;base64,")).toBe(true);
  });

  it("names a transform by its steps", () => {
    render(
      <ToolCallCard
        call={{ id: "c2", name: "transform_image", arguments: { path: "shot.png", steps: [{ op: "crop" }, { op: "box" }], format: "jpeg" } }}
        awaitingApproval={false}
        running={false}
        onDecide={() => {}}
      />,
    );
    expect(screen.getByText("Transform image")).toBeTruthy();
    expect(screen.getByText("shot.png · crop, box, to jpeg")).toBeTruthy();
  });

  it("offers image_edit on an OpenAI-compatible server once an edit model is set", async () => {
    const user = userEvent.setup();
    render(
      <ImageGenSection
        fixture={{ ...IMAGE_GEN_DEFAULTS, provider: "openai", url: "http://localhost:8000", model: "flux2-klein-4b" }}
        transformFixture
        modelsFixture={[]}
      />,
    );
    expect(screen.getByText("Offers image_generate.")).toBeTruthy();
    await user.type(screen.getByRole("textbox", { name: "Edit model (optional)" }), "flux2-klein-edit-4b");
    expect(screen.getByText("Offers image_generate and image_edit.")).toBeTruthy();
    expect(offeredTools({ ...IMAGE_GEN_DEFAULTS, provider: "openai", url: "http://x", model: "m", editModel: "" })).toEqual([
      "image_generate",
    ]);
  });
});
