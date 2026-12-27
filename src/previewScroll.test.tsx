import { render } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { expect, it } from "vitest";
import { PreviewRoot } from "./preview";

it("gives the preview gallery a scrollable root without unlocking the app shell", () => {
  const { container } = render(
    <PreviewRoot>
      <div>gallery</div>
    </PreviewRoot>,
  );
  const root = container.querySelector("[data-preview-root]");
  expect(root).toBeTruthy();
  expect(root?.classList.contains("preview-root")).toBe(true);

  const css = readFileSync("src/styles/native.css", "utf8");
  expect(css).toMatch(/html,\s*body,\s*#root\s*\{[^}]*overflow:\s*hidden/s);
  expect(css).toMatch(/\.preview-root\s*\{[^}]*height:\s*100vh[^}]*overflow-y:\s*auto/s);
});
