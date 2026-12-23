import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { CLI_PREVIEW_INSTALLED } from "../cli/status";
import { CommandLineSetting } from "./CommandLineSetting";

it("shows the installed path in plain words", () => {
  render(<CommandLineSetting previewStatus={CLI_PREVIEW_INSTALLED} />);
  expect(screen.getByText("Command line")).toBeTruthy();
  expect(screen.getByText(/Installed at \/usr\/local\/bin\/outrein/)).toBeTruthy();
  expect(screen.getByRole("button", { name: "Uninstall" })).toBeTruthy();
});
