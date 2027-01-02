import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { RoostToken } from "./RoostToken";

const logos = join(dirname(fileURLToPath(import.meta.url)), "../assets/roost-logos");

const token = (app: string) => {
  const { container } = render(<RoostToken who={null} app={app} size={22} />);
  return container;
};

describe("Roost tokens", () => {
  it.each([
    ["Claude Code", "Cl"],
    ["Codex", "Cx"],
    ["Cursor", "Cu"],
    ["Copilot", "Cp"],
    ["GitHub", "Gi"],
    ["Robin", "Ro"],
  ])("keeps letters for %s", (app, mark) => {
    const box = token(app);
    expect(box.textContent).toBe(mark);
    expect(box.querySelector("img")).toBeNull();
  });

  it("shows Grok Bot's own logo instead of letters", () => {
    const box = token("Grok Bot");
    expect(box.textContent).toBe("");
    const images = [...box.querySelectorAll("img")];
    expect(images).toHaveLength(2);
    const src = images.map((img) => decodeURIComponent(img.getAttribute("src") ?? "")).join(" ");
    expect(src).toMatch(/fill=['"]#000000['"]/);
    expect(src).toMatch(/fill=['"]#ffffff['"]/);
  });

  it("keeps the assistant's name for VoiceOver beside the token", () => {
    render(
      <button type="button" aria-label="Grok Bot">
        <RoostToken who={null} app="Grok Bot" size={26} />
        Grok Bot
      </button>,
    );
    expect(screen.getByRole("button", { name: "Grok Bot" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Grok Bot" }).querySelector("[aria-hidden]")).toBeTruthy();
  });

  it("loads every logo from the app, with no network URL", () => {
    const box = token("Grok Bot");
    for (const img of box.querySelectorAll("img")) {
      const src = img.getAttribute("src") ?? "";
      expect(src).not.toMatch(/^https?:\/\//);
      expect(src).not.toMatch(/^\/\//);
    }
    for (const name of ["GrokBot_Mark_Black.svg", "GrokBot_Mark_White.svg"]) {
      const svg = readFileSync(join(logos, name), "utf8");
      expect(svg.replace(/xmlns="http:\/\/www\.w3\.org\/2000\/svg"/g, "")).not.toMatch(/https?:\/\//);
    }
  });
});
