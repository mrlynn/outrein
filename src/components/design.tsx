import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  type Ref,
  type RefObject,
} from "react";
import { Box, InputBase, Typography } from "@mui/material";
import { PipScene } from "../art/PipScene";
import { cssVar, icon, layout, radius, space, typeScale } from "../design/tokens";

/** One card: elevated paper, 16px corners, the shared card shadow. */
export function Card({
  children,
  padding = space[4],
  sx,
}: {
  children: ReactNode;
  padding?: number;
  sx?: Record<string, unknown>;
}) {
  return (
    <Box
      sx={{
        p: `${padding}px`,
        borderRadius: `${radius.lg}px`,
        bgcolor: cssVar.elevated,
        boxShadow: cssVar.shadowCard,
        ...sx,
      }}
    >
      {children}
    </Box>
  );
}

/** A section label: sentence case, quiet ink, optional trailing action. */
export function SectionHeader({
  children,
  action,
}: {
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <Box sx={{ display: "flex", alignItems: "baseline", gap: 1.5, mb: 1.25 }}>
      <Typography
        component="h2"
        sx={{
          flex: 1,
          m: 0,
          fontSize: typeScale.small,
          fontWeight: 600,
          color: cssVar.label2,
        }}
      >
        {children}
      </Typography>
      {action}
    </Box>
  );
}

/** Empty list or page: Pip, a title, a sentence, and an optional action. */
export function EmptyState({
  title,
  body,
  action,
  scene = "empty",
}: {
  title: string;
  body: string;
  action?: ReactNode;
  scene?: "empty" | "search";
}) {
  return (
    <Box sx={{ py: 8, px: 2, textAlign: "center" }}>
      <PipScene scene={scene} size={88} />
      <Typography sx={{ fontSize: 19, fontWeight: 600, mb: 0.75 }}>{title}</Typography>
      <Typography
        sx={{
          fontSize: typeScale.body,
          color: cssVar.label2,
          maxWidth: 420,
          mx: "auto",
          lineHeight: 1.5,
        }}
      >
        {body}
      </Typography>
      {action && <Box sx={{ mt: 2 }}>{action}</Box>}
    </Box>
  );
}

/** Inline error, using the red token rather than a one-off hex. */
export function ErrorState({ children }: { children: ReactNode }) {
  return (
    <Box
      role="alert"
      sx={{
        mb: 2,
        px: 1.5,
        py: 1.25,
        borderRadius: cssVar.radiusSm,
        bgcolor: "color-mix(in srgb, var(--oh-red) 12%, transparent)",
        color: cssVar.label,
        fontSize: typeScale.body,
        lineHeight: 1.45,
      }}
    >
      {children}
    </Box>
  );
}

/** A reading or document column with a sensible max width. */
export function ContentColumn({
  children,
  width = layout.page,
  sx,
}: {
  children: ReactNode;
  width?: number;
  sx?: Record<string, unknown>;
}) {
  return (
    <Box sx={{ maxWidth: width, width: "100%", mx: "auto", px: { xs: 3, sm: 5 }, ...sx }}>
      {children}
    </Box>
  );
}

/** Quiet search field used on Activity, Memory, and Shared recipes. ⌘F focuses it. */
export function SearchField({
  value,
  onChange,
  placeholder,
  label,
  inputRef,
  maxWidth = 420,
}: {
  value: string;
  onChange: (value: string) => void;
  placeholder: string;
  label: string;
  inputRef?: Ref<HTMLInputElement>;
  maxWidth?: number | string;
}) {
  return (
    <InputBase
      value={value}
      onChange={(e) => onChange(e.target.value)}
      placeholder={placeholder}
      inputRef={inputRef}
      inputProps={{ "aria-label": label, "data-page-search": "" }}
      sx={{
        width: "100%",
        maxWidth,
        mb: 1.5,
        px: `${space[3]}px`,
        py: `${space[2]}px`,
        fontSize: typeScale.body,
        borderRadius: `${radius.sm}px`,
        border: `0.5px solid ${cssVar.separator}`,
        bgcolor: cssVar.elevated,
        color: cssVar.label,
        "&:hover": { borderColor: cssVar.label3 },
        "&:focus-within": { outline: `3px solid ${cssVar.accentRing}` },
      }}
    />
  );
}

/** Focus the page search field on ⌘F / Ctrl+F. */
export function usePageSearch(ref: RefObject<HTMLInputElement | null>) {
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.shiftKey || event.altKey) return;
      if (event.key.toLowerCase() !== "f") return;
      event.preventDefault();
      event.stopPropagation();
      ref.current?.focus();
      ref.current?.select();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [ref]);
}

/** Move focus between `[data-row]` items inside the nearest `[data-rows]`. */
export function moveRowFocus(current: HTMLElement, key: string): boolean {
  if (key !== "ArrowDown" && key !== "ArrowUp" && key !== "Home" && key !== "End") return false;
  const rows = [...(current.closest("[data-rows]")?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];
  if (!rows.length) return false;
  const index = rows.indexOf(current);
  const next =
    key === "Home" ? rows[0] : key === "End" ? rows[rows.length - 1] : rows[index + (key === "ArrowDown" ? 1 : -1)];
  if (!next) return false;
  next.focus();
  return true;
}

/** A list row: hover, pressed, and a keyboard focus ring. */
export function ListRow({
  children,
  onOpen,
  label,
}: {
  children: ReactNode;
  onOpen?: () => void;
  label?: string;
}) {
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (moveRowFocus(event.currentTarget, event.key)) {
      event.preventDefault();
      return;
    }
    if (onOpen && (event.key === "Enter" || event.key === " ")) {
      if ((event.target as HTMLElement).closest("button, a, input, textarea")) return;
      event.preventDefault();
      onOpen();
    }
  };
  return (
    <Box
      component="li"
      data-row
      tabIndex={0}
      aria-label={label}
      onKeyDown={onKeyDown}
      sx={{
        display: "flex",
        alignItems: "flex-start",
        flexWrap: "wrap",
        gap: `${space[2]}px ${space[3]}px`,
        px: `${space[3]}px`,
        py: `${space[3]}px`,
        borderRadius: `${radius.sm}px`,
        "&:hover": { bgcolor: cssVar.fill },
        "&:active": { bgcolor: cssVar.fill2 },
        "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: -2 },
      }}
    >
      {children}
    </Box>
  );
}

/** Compact status mark: quiet, waiting, failed, or selected. */
export function StatusPill({
  children,
  tone = "quiet",
}: {
  children: ReactNode;
  tone?: "quiet" | "lamp" | "danger" | "accent";
}) {
  const color =
    tone === "lamp" ? cssVar.lamp : tone === "danger" ? cssVar.red : tone === "accent" ? cssVar.accent : cssVar.label2;
  const wash =
    tone === "lamp"
      ? "color-mix(in srgb, var(--oh-lamp) 14%, transparent)"
      : tone === "danger"
        ? "color-mix(in srgb, var(--oh-red) 14%, transparent)"
        : tone === "accent"
          ? cssVar.accentSoft
          : cssVar.fill;
  return (
    <Box
      component="span"
      sx={{
        display: "inline-flex",
        alignItems: "center",
        height: 22,
        px: `${space[2]}px`,
        borderRadius: `${radius.xs}px`,
        fontSize: typeScale.caption,
        fontWeight: 600,
        lineHeight: 1,
        color,
        bgcolor: wash,
        whiteSpace: "nowrap",
      }}
    >
      {children}
    </Box>
  );
}

/** Reserved loading block so a list does not jump when data arrives. */
export function LoadingState({ label }: { label: string }) {
  return (
    <Box role="status" aria-live="polite" sx={{ py: 8, px: 2, textAlign: "center", minHeight: 220 }}>
      <Typography sx={{ fontSize: typeScale.body, color: cssVar.label2 }}>{label}</Typography>
    </Box>
  );
}

/** Quiet filter chip used on toolbars. */
export function FilterChip({
  label,
  on,
  onClick,
}: {
  label: string;
  on: boolean;
  onClick: () => void;
}) {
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
        fontSize: typeScale.small,
        fontWeight: 600,
        px: 1.2,
        height: 30,
        borderRadius: `${radius.sm}px`,
        color: on ? cssVar.label : cssVar.label2,
        bgcolor: on ? cssVar.accentSoft : cssVar.fill,
        "&:hover": { bgcolor: on ? cssVar.accentSoft : cssVar.fill2 },
        "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}` },
      }}
    >
      {label}
    </Box>
  );
}

/** Horizontal toolbar of chips or actions. */
export function Toolbar({
  label,
  children,
}: {
  label: string;
  children: ReactNode;
}) {
  return (
    <Box
      role="toolbar"
      aria-label={label}
      sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 0.75, mb: 1.5 }}
    >
      {children}
    </Box>
  );
}

const SPLIT_MIN = 220;
const SPLIT_MAX = 520;

function clamp(n: number, min: number, max: number) {
  return Math.min(max, Math.max(min, n));
}

/**
 * List + detail split. The list pane is resizable on wide windows and stacks
 * above the detail on a narrow one.
 */
export function SplitPane({
  list,
  detail,
  defaultListWidth = layout.list,
  storageKey,
  listLabel = "List",
  stackBelow = 900,
}: {
  list: ReactNode;
  detail: ReactNode;
  defaultListWidth?: number;
  storageKey?: string;
  listLabel?: string;
  stackBelow?: number;
}) {
  const rootRef = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(true);
  const [listWidth, setListWidth] = useState(() => {
    if (!storageKey) return defaultListWidth;
    const raw = localStorage.getItem(storageKey);
    if (raw == null || raw === "") return defaultListWidth;
    const saved = Number(raw);
    return Number.isFinite(saved) ? clamp(saved, SPLIT_MIN, SPLIT_MAX) : defaultListWidth;
  });
  const drag = useRef<{ x: number; width: number } | null>(null);

  useEffect(() => {
    const node = rootRef.current;
    if (!node || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => {
      if (entry.contentRect.width > 0) setWide(entry.contentRect.width >= stackBelow);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [stackBelow]);

  const persist = useCallback(
    (next: number) => {
      const width = clamp(next, SPLIT_MIN, SPLIT_MAX);
      setListWidth(width);
      if (storageKey) localStorage.setItem(storageKey, String(Math.round(width)));
    },
    [storageKey],
  );

  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    drag.current = { x: event.clientX, width: listWidth };
    event.currentTarget.setPointerCapture?.(event.pointerId);
  };
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    persist(drag.current.width + (event.clientX - drag.current.x));
  };
  const onPointerUp = () => {
    drag.current = null;
  };
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      persist(listWidth - 16);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      persist(listWidth + 16);
    }
  };

  if (!detail) {
    return (
      <Box ref={rootRef} sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
        {list}
      </Box>
    );
  }

  return (
    <Box
      ref={rootRef}
      sx={{
        flex: 1,
        minHeight: 0,
        display: "flex",
        flexDirection: wide ? "row" : "column",
        borderTop: `1px solid ${cssVar.separator}`,
      }}
    >
      <Box
        data-rows
        aria-label={listLabel}
        sx={{
          width: wide ? listWidth : "100%",
          flexShrink: 0,
          maxHeight: wide ? "none" : 280,
          overflowY: "auto",
          px: 1.5,
          pt: 1.5,
          pb: 4,
          borderRight: wide ? `1px solid ${cssVar.separator}` : 0,
          borderBottom: wide ? 0 : `1px solid ${cssVar.separator}`,
        }}
      >
        {list}
      </Box>
      {wide && (
        <Box
          role="separator"
          aria-orientation="vertical"
          aria-label="Resize list"
          aria-valuenow={Math.round(listWidth)}
          aria-valuemin={SPLIT_MIN}
          aria-valuemax={SPLIT_MAX}
          tabIndex={0}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onKeyDown={onKeyDown}
          sx={{
            width: 8,
            flexShrink: 0,
            cursor: "col-resize",
            bgcolor: "transparent",
            "&:hover, &:focus-visible": { bgcolor: cssVar.accentSoft },
            "&:focus-visible": { outline: `3px solid ${cssVar.accentRing}`, outlineOffset: -2 },
          }}
        />
      )}
      <Box sx={{ flex: 1, minWidth: 0, minHeight: 0, display: "flex", flexDirection: "column" }}>{detail}</Box>
    </Box>
  );
}

/** A side panel that sits beside a main column, with a hairline and its own scroll. */
export function SidePanel({
  children,
  width,
  label,
}: {
  children: ReactNode;
  width?: number | string;
  label: string;
}) {
  return (
    <Box
      component="aside"
      aria-label={label}
      sx={{
        width: width ?? "100%",
        minWidth: 0,
        minHeight: 0,
        display: "flex",
        flexDirection: "column",
        overflow: "hidden",
        borderLeft: `1px solid ${cssVar.separator}`,
        bgcolor: cssVar.content,
      }}
    >
      {children}
    </Box>
  );
}

export const ICON = icon;
