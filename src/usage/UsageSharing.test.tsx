import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import example from "../../site/src/lib/usage/example.json";
import type { UsageReport, UsageSharingView } from "./types";
import { describeReport, UsageAsk, UsageSharingSetting, UsageSheet, type UsageIo } from "./UsageSharing";

const report = example as unknown as UsageReport;

function sharing(over: Partial<UsageSharingView> = {}) {
  let view: UsageSharingView = { enabled: false, sends: true, ask: false, next: report, last: null, canForget: false, forgetting: false, ...over };
  const io = {
    getUsageSharing: vi.fn(async () => view),
    setUsageSharing: vi.fn(async (on: boolean) => (view = { ...view, enabled: on, ask: false, canForget: view.canForget || on })),
    forgetUsage: vi.fn(async () => (view = { ...view, enabled: false, canForget: false })),
  } satisfies UsageIo;
  return io;
}

it("puts every field of the report in words", () => {
  const said = describeReport(report).flatMap((r) => r.field);
  expect([...said, "format"].sort()).toEqual(Object.keys(report).sort());
});

it("is off until someone turns it on", async () => {
  const io = sharing();
  render(<UsageSharingSetting io={io} />);
  const toggle = screen.getByRole<HTMLInputElement>("switch", { name: /Share how you use Outrein/ });
  await waitFor(() => expect(io.getUsageSharing).toHaveBeenCalled());
  expect(toggle.checked).toBe(false);
  await userEvent.click(toggle);
  await waitFor(() => expect(toggle.checked).toBe(true));
  expect(io.setUsageSharing).toHaveBeenCalledWith(true);
});

it("shows the exact data before the choice", async () => {
  const io = sharing();
  render(<UsageSheet open io={io} onClose={() => {}} />);
  await userEvent.click(await screen.findByRole("button", { name: "Show the exact data" }));
  expect(JSON.parse(screen.getByLabelText("The exact data").textContent ?? "")).toEqual(report);
  expect(io.setUsageSharing).not.toHaveBeenCalled();
});

it("deletes only after a second yes", async () => {
  const io = sharing({ enabled: true, canForget: true });
  render(<UsageSheet open io={io} onClose={() => {}} />);
  await userEvent.click(await screen.findByRole("button", { name: /Delete what this Mac sent/ }));
  expect(io.forgetUsage).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("button", { name: "Delete it all" }));
  await screen.findByRole("button", { name: "Start sharing" });
  expect(io.forgetUsage).toHaveBeenCalledOnce();
  expect(screen.queryByRole("button", { name: /Delete what this Mac sent/ })).toBeNull();
});

it("Home asks once, and a no ends it", async () => {
  const io = sharing({ ask: true });
  render(<UsageAsk io={io} />);
  await userEvent.click(await screen.findByRole("button", { name: "No thanks" }));
  expect(screen.queryByText(/help make Outrein better/)).toBeNull();
  expect(io.setUsageSharing).toHaveBeenCalledWith(false);
});

it("Home's question goes once they start sharing", async () => {
  const io = sharing({ ask: true });
  render(<UsageAsk io={io} />);
  await userEvent.click(await screen.findByRole("button", { name: "Show me" }));
  await userEvent.click(await screen.findByRole("button", { name: "Start sharing" }));
  await userEvent.click(await screen.findByRole("button", { name: "Done" }));
  expect(io.setUsageSharing).toHaveBeenCalledWith(true);
  await waitFor(() => expect(screen.queryByText(/help make Outrein better/)).toBeNull());
});

it("Home stays quiet when there is nothing to ask", async () => {
  const io = sharing();
  const { container } = render(<UsageAsk io={io} />);
  await waitFor(() => expect(io.getUsageSharing).toHaveBeenCalled());
  expect(container.textContent).toBe("");
});
