import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { CLI_PREVIEW_INSTALLED } from "../cli/status";
import { CliSheet } from "./CliSheet";

it("asks you to type outrein in a new Terminal window", () => {
  render(
    <CliSheet
      open
      mode="confirm"
      status={CLI_PREVIEW_INSTALLED}
      working={false}
      error={null}
      onClose={() => {}}
      onInstall={() => {}}
      onInstallUser={() => {}}
      onFix={() => {}}
    />,
  );
  expect(screen.getByText("Type outrein in a new Terminal window")).toBeTruthy();
  expect(screen.getByText("outrein --help")).toBeTruthy();
  expect(screen.getByText("outrein prove --suite quick")).toBeTruthy();
});

it("explains a foreign file and does not offer to overwrite it", () => {
  render(
    <CliSheet
      open
      mode="install"
      status={{
        ...CLI_PREVIEW_INSTALLED,
        state: "foreign",
        message: "Something else is at /usr/local/bin/outrein. Outrein will not overwrite it.",
      }}
      working={false}
      error={null}
      onClose={() => {}}
      onInstall={() => {}}
      onInstallUser={() => {}}
      onFix={() => {}}
    />,
  );
  expect(screen.getAllByText(/will not overwrite it/).length).toBeGreaterThan(0);
  expect(screen.queryByRole("button", { name: "Install" })).toBeNull();
  expect(screen.getByRole("button", { name: "Install for this user only" })).toBeTruthy();
});
