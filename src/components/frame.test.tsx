import { useState } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { ChromeProvider, ScreenFrame, SectionHost, TabBar, useChromeState } from "./frame";

function Toolbar() {
  const chrome = useChromeState();
  return (
    <div>
      <span data-testid="compact">{chrome.compactTitle ?? ""}</span>
      {chrome.hasBack && (
        <button type="button" onClick={chrome.pressBack}>
          Back
        </button>
      )}
    </div>
  );
}

describe("ScreenFrame", () => {
  it("shows the large title, and the toolbar title after the heading scrolls away", async () => {
    const Original = globalThis.IntersectionObserver;
    class FakeObserver implements IntersectionObserver {
      readonly root = null;
      readonly rootMargin = "";
      readonly scrollMargin = "";
      readonly thresholds = [0.6];
      constructor(private readonly callback: IntersectionObserverCallback) {}
      observe(): void {
        queueMicrotask(() => {
          this.callback([{ isIntersecting: false } as IntersectionObserverEntry], this);
        });
      }
      unobserve(): void {}
      disconnect(): void {}
      takeRecords(): IntersectionObserverEntry[] {
        return [];
      }
    }
    vi.stubGlobal("IntersectionObserver", FakeObserver);
    render(
      <ChromeProvider>
        <Toolbar />
        <ScreenFrame title="Explore">
          <p>Library</p>
        </ScreenFrame>
      </ChromeProvider>,
    );
    expect(screen.getByRole("heading", { name: "Explore" })).toBeTruthy();
    expect(screen.getByTestId("compact").textContent).toBe("");
    await vi.waitFor(() => {
      expect(screen.getByTestId("compact").textContent).toBe("Explore");
    });
    globalThis.IntersectionObserver = Original;
    vi.unstubAllGlobals();
  });

  it("puts Back on ⌘[ and the toolbar button", async () => {
    const onBack = vi.fn();
    const user = userEvent.setup();
    render(
      <ChromeProvider>
        <Toolbar />
        <ScreenFrame title="Qwen2.5" onBack={onBack}>
          <p>Detail</p>
        </ScreenFrame>
      </ChromeProvider>,
    );
    fireEvent.keyDown(window, { key: "[", metaKey: true });
    expect(onBack).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Back" }));
    expect(onBack).toHaveBeenCalledTimes(2);
  });
});

describe("SectionHost", () => {
  it("keeps a hidden screen's state", async () => {
    const user = userEvent.setup();
    function Harness({ active }: { active: boolean }) {
      return (
        <SectionHost active={active}>
          <Remembered />
        </SectionHost>
      );
    }
    function Remembered() {
      const [value, setValue] = useState("model");
      return <input aria-label="Open page" value={value} onChange={(event) => setValue(event.target.value)} />;
    }
    const { rerender } = render(<Harness active />);
    const field = screen.getByLabelText("Open page");
    await user.clear(field);
    await user.type(field, "detail");
    rerender(<Harness active={false} />);
    expect(screen.getByLabelText("Open page", { hidden: true }).closest("[hidden]")).toBeTruthy();
    rerender(<Harness active />);
    expect(screen.getByLabelText("Open page")).toHaveProperty("value", "detail");
  });
});

describe("TabBar", () => {
  it("moves selection with the arrow keys", async () => {
    const user = userEvent.setup();
    function Harness() {
      const [value, setValue] = useState("installed");
      return (
        <>
          <TabBar
            label="Source"
            value={value}
            panelId="explore-source"
            options={[
              { id: "installed", label: "On this Mac" },
              { id: "hub", label: "Hugging Face" },
            ]}
            onChange={setValue}
          />
          <div role="tabpanel" id="explore-source">
            {value}
          </div>
        </>
      );
    }
    render(<Harness />);
    screen.getByRole("tab", { name: "On this Mac" }).focus();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Hugging Face" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("tab", { name: "Hugging Face" }).getAttribute("aria-controls")).toBe("explore-source");
    expect(screen.getByRole("tabpanel").textContent).toBe("hub");
  });
});
