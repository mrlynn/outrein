import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
} from "react";
import { Box, Typography } from "@mui/material";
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

/** A section label: small caps, quiet ink, optional trailing action. */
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
          fontSize: typeScale.caption,
          fontWeight: 600,
          letterSpacing: "0.14em",
          textTransform: "uppercase",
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
