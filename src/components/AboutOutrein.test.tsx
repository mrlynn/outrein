import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import AboutOutrein from "./AboutOutrein";

vi.mock("../art/Panorama", () => ({
  Panorama: ({ label }: { label: string }) => <div role="img" aria-label={label} />,
}));

it("lets readers change the plate, discover Pip’s note and close the letter", async () => {
  const user = userEvent.setup();
  const close = vi.fn();
  render(<AboutOutrein close={close} />);
  expect(screen.getByRole("img", { name: "The mill by day" })).toBeTruthy();
  await user.click(screen.getByRole("button", { name: "Night" }));
  expect(screen.getByRole("img", { name: "The lighthouse at night" })).toBeTruthy();
  expect(screen.getByRole("link", { name: /portfolio/ }).getAttribute("href")).toBe("https://mlynn.org");
  const note = screen.getByText(/postscript from Pip/);
  expect(note.closest("details")?.open).toBe(false);
  await user.click(note);
  expect(note.closest("details")?.open).toBe(true);
  await user.click(screen.getByRole("button", { name: "Done" }));
  expect(close).toHaveBeenCalledOnce();
});
