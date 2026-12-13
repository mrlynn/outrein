import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { prepareMath } from "./math";
import { highlight, resolveLang } from "./highlight";
import { MessageBubble } from "../components/MessageBubble";

vi.mock("./mermaid", () => ({
  renderMermaid: vi.fn(async (code: string) => {
    if (code.includes("broken")) throw new Error("Parse error on line 1\nmore detail");
    return '<svg data-testid="diagram"><text>A to B</text></svg>';
  }),
}));

describe("prepareMath", () => {
  it("rewrites bracket math to dollar math", () => {
    expect(prepareMath("so \\(x^2\\) and \\[\\int f\\]")).toBe("so $x^2$ and \n$$\n\\int f\n$$\n");
  });

  it("keeps prices as text", () => {
    expect(prepareMath("It costs $5 and $1,200.50, or $3k.")).toBe("It costs \\$5 and \\$1,200.50, or \\$3k.");
  });

  it("leaves real math that starts with a digit", () => {
    expect(prepareMath("$2x + 1$")).toBe("$2x + 1$");
  });

  it("never touches code", () => {
    const md = "Use `$5` here\n```bash\necho \\(x\\) $5\n```\nthen \\(y\\)";
    expect(prepareMath(md)).toBe("Use `$5` here\n```bash\necho \\(x\\) $5\n```\nthen $y$");
  });
});

describe("highlight", () => {
  it("knows common fence labels", () => {
    expect(resolveLang("ts")).toBe("typescript");
    expect(resolveLang("zsh")).toBe("bash");
    expect(resolveLang("Rust")).toBe("rust");
    expect(resolveLang("brainfuck")).toBeNull();
    expect(resolveLang(undefined)).toBeNull();
  });

  it("colours code for light and dark", async () => {
    const html = await highlight("const answer = 42;", "ts");
    expect(html).toContain('class="shiki');
    expect(html).toContain("--shiki-dark");
    expect(html).toContain("answer");
  });

  it("returns null for languages it does not load", async () => {
    expect(await highlight("+++", "brainfuck")).toBeNull();
  });
});

describe("rendered replies", () => {
  it("highlights a finished code block and keeps Copy", async () => {
    const { container } = render(<MessageBubble role="assistant" content={"```rust\nfn main() {}\n```"} model="m" />);
    await waitFor(() => expect(container.querySelector(".oh-shiki .shiki")).toBeTruthy());
    expect(screen.getByRole("button", { name: "Copy code" })).toBeTruthy();
  });

  it("waits until streaming ends before highlighting", async () => {
    const { container } = render(<MessageBubble role="assistant" content={"```rust\nfn main() {}\n```"} model="m" streaming />);
    await new Promise((r) => setTimeout(r, 50));
    expect(container.querySelector(".oh-shiki")).toBeNull();
    expect(container.textContent).toContain("fn main() {}");
  });

  it("renders math with KaTeX", () => {
    const { container } = render(<MessageBubble role="assistant" content={"Euler: $e^{i\\pi} + 1 = 0$"} model="m" />);
    expect(container.querySelector(".katex")).toBeTruthy();
  });

  it("draws Mermaid diagrams and can show their code", async () => {
    const user = userEvent.setup();
    render(<MessageBubble role="assistant" content={"```mermaid\ngraph TD; A-->B\n```"} model="m" />);
    expect(await screen.findByTestId("diagram")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Show code" }));
    expect(screen.queryByTestId("diagram")).toBeNull();
    expect(screen.getByText(/graph TD/)).toBeTruthy();
  });

  it("falls back to the code when a diagram can't be drawn", async () => {
    render(<MessageBubble role="assistant" content={"```mermaid\nbroken\n```"} model="m" />);
    expect(await screen.findByText(/Couldn't draw it: Parse error on line 1/)).toBeTruthy();
    expect(screen.getByText("broken")).toBeTruthy();
  });
});
