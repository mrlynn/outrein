import { render, screen } from "@testing-library/react";
import { expect, test } from "vitest";
import { Words } from "./screens/Words";

test("a reply is drawn, not shown as it was typed", () => {
  const { container } = render(<Words text={"**Your Mac**\n- Read `notes.md`\n- Add events\n\n| Seed | Month |\n| --- | --- |\n| Peas | March |"} />);
  expect(container.querySelector("strong")?.textContent).toBe("Your Mac");
  expect(container.querySelectorAll("li")).toHaveLength(2);
  expect(container.querySelector("li code")?.textContent).toBe("notes.md");
  expect(container.querySelector(".wide td")?.textContent).toBe("Peas");
  expect(container.textContent).not.toMatch(/\*\*|`/);
});

test("a reply can't load a picture or open anything but a web page or a mail", () => {
  const { container } = render(<Words text={"![a map](https://example.com/x.png) [run](outrein://do) [read](https://example.com)"} />);
  expect(container.querySelector("img")).toBeNull();
  expect(screen.getAllByRole("link").map((a) => a.textContent)).toEqual(["read"]);
});
