import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, it, vi } from "vitest";
import { MovedMail } from "./MovedMail";
import { ToolCallCard } from "./ToolCallCard";
import { api, type Message } from "../api";
import { mailMoved } from "../ui/made";

afterEach(() => vi.restoreAllMocks());

const ID = "0b8f6a52-5d0e-4c59-9d0c-3a1f5a0c7e11";

it("brings archived emails back, and says why when it can't", async () => {
  vi.spyOn(api, "mailMove").mockResolvedValue({ id: ID, emails: 1240, trash: false, back: false });
  const undo = vi.spyOn(api, "undoMailMove").mockRejectedValueOnce("Gmail couldn't be reached.");
  render(<MovedMail id={ID} />);
  await userEvent.click(await screen.findByRole("button", { name: "Undo" }));
  expect((await screen.findByRole("alert")).textContent).toContain("couldn't be reached");
  undo.mockResolvedValue({ id: ID, emails: 1240, trash: false, back: true });
  await userEvent.click(screen.getByRole("button", { name: "Undo" }));
  expect(await screen.findByText(/back in your inbox/)).toBeTruthy();
  expect(screen.queryByRole("button")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
});

it("says when they are in the trash", async () => {
  vi.spyOn(api, "mailMove").mockResolvedValue({ id: ID, emails: 2, trash: true, back: false });
  render(<MovedMail id={ID} />);
  expect(await screen.findByText("2 emails in the trash")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Undo" })).toBeTruthy();
});

it("finds the move in what the step answered, also after an error", () => {
  const tool = (toolName: string, content: string) => ({ role: "tool", toolName, content }) as Message;
  const step = "Gmail__archive_emails";
  expect(mailMoved([tool(step, `Done: 3 emails archived. [${ID}]`), tool(step, "Error: none match."), tool("Gmail__reply", `[${ID}]`), tool("Gmail__trash_emails", `Error: busy. [${ID}]`)])).toEqual([ID, ID]);
});

it("lists the emails one yes is about", async () => {
  const onDecide = vi.fn();
  render(
    <ToolCallCard
      call={{ id: "c", name: "Gmail__archive_emails", arguments: { query: "category:promotions" } }}
      result={undefined}
      awaitingApproval
      approvalHint={{
        connect: { app: "gmail", action: "archive 312 emails", details: [], emails: { list: [{ from: '"Shop" <news@shop.example>', subject: "Half off" }], more: 311 } },
      }}
      running
      model="Maily"
      onDecide={onDecide}
    />,
  );
  expect(screen.getByText("Maily wants to archive 312 emails")).toBeTruthy();
  expect(screen.getByText("Shop")).toBeTruthy();
  expect(screen.getByText("and 311 more")).toBeTruthy();
  await userEvent.click(screen.getByRole("button", { name: "Allow" }));
  expect(onDecide).toHaveBeenCalledTimes(1);
});
