import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { UpdateSheet } from "./UpdateSheet";

it("offers Restart to Update and warns when work is still going", async () => {
  const user = userEvent.setup();
  const onRestart = vi.fn();
  render(
    <UpdateSheet
      open
      version="0.4.0"
      currentVersion="0.3.0"
      notes="Faster starts."
      downloaded
      busyMessage="Outrein is still working on a reply. Restart when it finishes."
      error={null}
      working={false}
      onClose={() => {}}
      onDownload={() => {}}
      onRestart={onRestart}
    />,
  );
  expect(screen.getByText("Update ready")).toBeTruthy();
  expect(screen.getByText("Faster starts.")).toBeTruthy();
  expect(screen.getByRole("status").textContent).toMatch(/reply/);
  await user.click(screen.getByRole("button", { name: "Restart to Update" }));
  expect(onRestart).toHaveBeenCalledOnce();
});
