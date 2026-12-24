import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { Card, EmptyState, ErrorState, FilterChip, ListRow, LoadingState, SearchField, SectionHeader, SplitPane, StatusPill, Toolbar } from "./design";

describe("design primitives", () => {
  it("renders a card, a section header, and an empty state", () => {
    render(
      <>
        <SectionHeader>Built in</SectionHeader>
        <Card>
          <p>Poetry Assistant</p>
        </Card>
        <EmptyState title="No runs yet" body="Start a chat, then come back." />
      </>,
    );
    expect(screen.getByRole("heading", { name: "Built in" })).toBeTruthy();
    expect(screen.getByText("Poetry Assistant")).toBeTruthy();
    expect(screen.getByText("No runs yet")).toBeTruthy();
    expect(screen.getByText("Start a chat, then come back.")).toBeTruthy();
  });

  it("announces an error", () => {
    render(<ErrorState>The model server did not answer.</ErrorState>);
    expect(screen.getByRole("alert").textContent).toContain("The model server did not answer.");
  });

  it("toggles a filter chip", async () => {
    const user = userEvent.setup();
    const onClick = vi.fn();
    render(
      <Toolbar label="Filter runs">
        <FilterChip label="Chat" on={false} onClick={onClick} />
      </Toolbar>,
    );
    await user.click(screen.getByRole("button", { name: "Chat" }));
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("keeps the default list width when nothing is saved", () => {
    render(
      <div style={{ width: 1000, height: 400 }}>
        <SplitPane list={<p>Runs</p>} detail={<p>Trace</p>} defaultListWidth={400} storageKey="outrein.testSplit" />
      </div>,
    );
    expect(screen.getByRole("separator", { name: "Resize list" }).getAttribute("aria-valuenow")).toBe("400");
  });

  it("renders search, a row, a status pill, and a loading state", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    render(
      <>
        <SearchField value="" onChange={onChange} placeholder="Search activity" label="Search activity" />
        <ul>
          <ListRow label="A running job">Running</ListRow>
        </ul>
        <StatusPill tone="danger">Failed</StatusPill>
        <LoadingState label="Loading activity…" />
      </>,
    );
    await user.type(screen.getByRole("textbox", { name: "Search activity" }), "q");
    expect(onChange).toHaveBeenCalled();
    expect(screen.getByRole("listitem", { name: "A running job" })).toBeTruthy();
    expect(screen.getByText("Failed")).toBeTruthy();
    expect(screen.getByRole("status").textContent).toContain("Loading activity");
  });

  it("resizes the list pane from the keyboard", async () => {
    const user = userEvent.setup();
    render(
      <div style={{ width: 1000, height: 400 }}>
        <SplitPane list={<p>Runs</p>} detail={<p>Trace</p>} defaultListWidth={300} />
      </div>,
    );
    const handle = screen.getByRole("separator", { name: "Resize list" });
    handle.focus();
    await user.keyboard("{ArrowRight}");
    expect(handle.getAttribute("aria-valuenow")).toBe("316");
  });
});
