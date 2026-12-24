import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { RecipeBuilder, filledPreviewDocument } from "./RecipeBuilder";
import { blankDocument, previewValidate, type RecipeDocument } from "../recipes/document";

describe("RecipeBuilder", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("updates the live preview as the form changes", async () => {
    const user = userEvent.setup();
    render(<RecipeBuilder validate={async (doc) => previewValidate(doc)} onSaved={() => {}} onCancel={() => {}} />);
    await user.type(screen.getByLabelText("Name"), "Garden notes");
    await user.type(screen.getByLabelText("One-line promise"), "Keep a quiet log of the garden.");
    expect(screen.getByLabelText("Live preview").textContent).toContain("Garden notes");
    expect(screen.getByLabelText("Live preview").textContent).toContain("Keep a quiet log of the garden.");
  });

  it("reorders stages from the keyboard and the move buttons", async () => {
    const user = userEvent.setup();
    render(
      <RecipeBuilder
        initial={filledPreviewDocument()}
        validate={async (doc) => previewValidate(doc)}
        onSaved={() => {}}
        onCancel={() => {}}
      />,
    );
    const first = screen.getByRole("option", { name: /Notice/ });
    first.focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    const labels = screen.getAllByRole("option").map((node) => node.textContent ?? "");
    expect(labels[0]).toContain("Next");
    expect(labels[1]).toContain("Notice");
    await user.click(screen.getByRole("button", { name: "Move Notice up" }));
    const again = screen.getAllByRole("option").map((node) => node.textContent ?? "");
    expect(again[0]).toContain("Notice");
  });

  it("shows a plain-language problem next to the field and keeps Save off", async () => {
    const user = userEvent.setup();
    render(
      <RecipeBuilder
        initial={{ ...filledPreviewDocument(), name: "" }}
        editing
        validate={async (doc: RecipeDocument) => previewValidate(doc)}
        onSaved={() => {}}
        onCancel={() => {}}
      />,
    );
    expect((await screen.findByRole("alert")).textContent).toContain("Give this recipe a name.");
    expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(true);
    await user.type(screen.getByLabelText("Name"), "Garden notes");
    expect(screen.queryByText("Give this recipe a name.")).toBeNull();
    await waitFor(() => expect((screen.getByRole("button", { name: "Save" }) as HTMLButtonElement).disabled).toBe(false));
  });

  it("keeps Undo next to the stages after a delete", async () => {
    const user = userEvent.setup();
    render(
      <RecipeBuilder
        initial={filledPreviewDocument()}
        validate={async (doc) => previewValidate(doc)}
        onSaved={() => {}}
        onCancel={() => {}}
      />,
    );
    await user.click(screen.getByRole("button", { name: "Delete Notice" }));
    expect(screen.getByRole("status").textContent).toContain("Stage removed.");
    expect(screen.queryByRole("option", { name: /Notice/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Undo" }));
    expect(screen.getByRole("option", { name: /Notice/ })).toBeTruthy();
  });

  it("warns before leaving unsaved changes", async () => {
    const user = userEvent.setup();
    const onCancel = vi.fn();
    render(<RecipeBuilder initial={filledPreviewDocument()} validate={async (doc) => previewValidate(doc)} onSaved={() => {}} onCancel={onCancel} />);
    await user.type(screen.getByLabelText("Name"), " edited");
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("heading", { name: "Leave without saving?" })).toBeTruthy();
    expect(onCancel).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Leave" }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("says when no model is running", async () => {
    const user = userEvent.setup();
    render(
      <RecipeBuilder
        modelReady={false}
        validate={async (doc) => previewValidate(doc)}
        draftFromDescription={async () => blankDocument()}
        onSaved={() => {}}
        onCancel={() => {}}
      />,
    );
    expect(screen.getByText("No model is running. Start one, then try again.")).toBeTruthy();
    await user.type(screen.getByLabelText("Recipe description"), "Pack a weekend bag.");
    await user.click(screen.getByRole("button", { name: "Draft this recipe" }));
    expect(screen.getByRole("status").textContent).toContain("No model is running. Start one, then try again.");
  });
});
