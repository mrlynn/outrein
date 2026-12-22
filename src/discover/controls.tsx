import { useEffect, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { Box } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import { SplitPane } from "../components/design";
import { layout } from "../design/tokens";

export function SearchField({ value, onChange, placeholder, label }: { value: string; onChange: (v: string) => void; placeholder: string; label: string }) {
  return (
    <Box
      component="input"
      type="search"
      value={value}
      onChange={(e) => onChange(e.target.value)}
      placeholder={placeholder}
      aria-label={label}
      sx={{
        flex: "1 1 240px",
        minWidth: 0,
        border: 0,
        outline: 0,
        font: "inherit",
        fontSize: 15,
        px: 1.75,
        height: 36,
        borderRadius: "999px",
        color: "var(--oh-label)",
        bgcolor: "var(--oh-fill)",
        "&:focus": { boxShadow: "0 0 0 3px var(--oh-accent-ring)" },
      }}
    />
  );
}

export function FilterSelect({
  label,
  value,
  onChange,
  children,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  children: ReactNode;
}) {
  return (
    <Box
      component="select"
      aria-label={label}
      value={value}
      onChange={(event) => onChange(event.target.value)}
      sx={{
        border: 0,
        font: "inherit",
        fontSize: 15,
        fontWeight: 500,
        color: "var(--oh-label)",
        bgcolor: "var(--oh-fill)",
        borderRadius: "999px",
        px: 1.3,
        height: 36,
        cursor: "pointer",
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      {children}
    </Box>
  );
}

export function FilterToggle({ label, on, onClick }: { label: string; on: boolean; onClick: () => void }) {
  return (
    <Box
      component="button"
      type="button"
      aria-pressed={on}
      onClick={onClick}
      sx={{
        display: "inline-flex",
        alignItems: "center",
        gap: 0.5,
        border: 0,
        cursor: "pointer",
        font: "inherit",
        fontSize: 14,
        fontWeight: 500,
        px: 1.2,
        height: 30,
        borderRadius: "999px",
        color: "var(--oh-label)",
        bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)",
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      {on && <CheckIcon sx={{ fontSize: 16, color: "var(--oh-accent)" }} />}
      {label}
    </Box>
  );
}

/** A row in the left-hand list: the whole row selects, and the arrow keys move between rows. */
export function ListRow({ selected, label, onSelect, children }: { selected: boolean; label: string; onSelect: () => void; children: ReactNode }) {
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const rows = [...(e.currentTarget.closest("[data-rows]")?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
    const next = rows[rows.indexOf(e.currentTarget) + (e.key === "ArrowDown" ? 1 : -1)];
    if (!next) return;
    e.preventDefault();
    next.focus();
  };
  return (
    <Box
      component="button"
      type="button"
      data-row
      aria-label={label}
      aria-current={selected ? "true" : undefined}
      onClick={onSelect}
      onKeyDown={onKeyDown}
      sx={{
        display: "flex",
        alignItems: "center",
        gap: 1.5,
        width: "100%",
        px: 1.25,
        py: 1,
        border: 0,
        borderRadius: "12px",
        bgcolor: selected ? "var(--oh-accent-soft)" : "transparent",
        color: "inherit",
        font: "inherit",
        textAlign: "left",
        cursor: "pointer",
        "&:hover": { bgcolor: selected ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)", outlineOffset: "-3px" },
      }}
    >
      {children}
    </Box>
  );
}

/** A list on the left and the chosen thing on the right. The list pane resizes. */
export function Split({ list, detail }: { list: ReactNode; detail: ReactNode }) {
  if (!detail) {
    return (
      <Box sx={{ flex: 1, minHeight: 0, display: "flex", borderTop: "1px solid var(--oh-separator)" }}>
        <Box data-rows sx={{ width: "100%", overflowY: "auto", px: 4, pt: 1.5, pb: 4 }}>
          {list}
        </Box>
      </Box>
    );
  }
  return <SplitPane list={list} detail={detail} defaultListWidth={layout.hubList} storageKey="outrein.hubSplit" listLabel="Models" />;
}

/** True while the element is at least `min` wide. Starts true, so a test or the first paint shows both panes. */
export function useWide(ref: RefObject<HTMLElement | null>, min: number): boolean {
  const [wide, setWide] = useState(true);
  useEffect(() => {
    const node = ref.current;
    if (!node || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => {
      // A hidden section measures 0; keep the layout it had.
      if (entry.contentRect.width > 0) setWide(entry.contentRect.width >= min);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [ref, min]);
  return wide;
}
