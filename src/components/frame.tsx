import {
  createContext,
  useContext,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { Box, Popover, Typography } from "@mui/material";
import ArrowBackIcon from "@mui/icons-material/ArrowBackRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import type { Explainer } from "../api";
import { rovingIndex } from "../ui/keys";
import type { ModelMark } from "../ui/marks";
import { layout, typeScale } from "../design/tokens";

interface ChromeApi {
  setCompactTitle: (title: string | null) => void;
  setBack: (fn: (() => void) | null) => void;
}

interface ChromeState {
  compactTitle: string | null;
  hasBack: boolean;
  pressBack: () => void;
}

const ChromeApiContext = createContext<ChromeApi | null>(null);
const ChromeStateContext = createContext<ChromeState>({
  compactTitle: null,
  hasBack: false,
  pressBack: () => {},
});

export function useChromeState(): ChromeState {
  return useContext(ChromeStateContext);
}

/** Toolbar title and back button, shared by the app shell and the screenshot preview. */
export function ChromeProvider({ children }: { children: ReactNode }) {
  const [compactTitle, setCompactTitleState] = useState<string | null>(null);
  const [hasBack, setHasBack] = useState(false);
  const backRef = useRef<(() => void) | null>(null);
  const api = useMemo<ChromeApi>(
    () => ({
      setCompactTitle: (title) => setCompactTitleState((cur) => (cur === title ? cur : title)),
      setBack: (fn) => {
        backRef.current = fn;
        setHasBack((cur) => ((fn != null) === cur ? cur : fn != null));
      },
    }),
    [],
  );
  const state = useMemo<ChromeState>(
    () => ({
      compactTitle,
      hasBack,
      pressBack: () => backRef.current?.(),
    }),
    [compactTitle, hasBack],
  );
  return (
    <ChromeApiContext.Provider value={api}>
      <ChromeStateContext.Provider value={state}>{children}</ChromeStateContext.Provider>
    </ChromeApiContext.Provider>
  );
}

export function MarkGlyph({ mark, size = 8 }: { mark: ModelMark; size?: number }) {
  const common = { fill: mark.color, stroke: "none" };
  return (
    <Box component="svg" viewBox="0 0 12 12" aria-hidden sx={{ width: size, height: size, flexShrink: 0 }}>
      {mark.shape === "circle" && <circle cx="6" cy="6" r="5" {...common} />}
      {mark.shape === "square" && <rect x="1.5" y="1.5" width="9" height="9" rx="1.5" {...common} />}
      {mark.shape === "triangle" && <polygon points="6,1.2 11,10.8 1,10.8" {...common} />}
      {mark.shape === "diamond" && <polygon points="6,0.8 11.2,6 6,11.2 0.8,6" {...common} />}
    </Box>
  );
}

interface FrameProps {
  title: string;
  /** When false the screen is kept mounted but does not own the toolbar. */
  active?: boolean;
  /** Called for ⌘[ and the toolbar back button. */
  onBack?: () => void;
  actions?: ReactNode;
  /** Reading column. Chat uses a narrower one; Compare pins the title and fills the rest. */
  width?: number;
  layout?: "document" | "workspace";
  /** Use the full window width. Runs and other inspectors need the extra room. */
  fill?: boolean;
  /** Recipe chats already show the run title in the chrome. */
  hideTitle?: boolean;
  /**
   * The chat column: messages, the cards above the composer and the composer
   * itself share one width and one side gutter, so their edges line up.
   */
  column?: boolean;
  footer?: ReactNode;
  /** A line above the title, such as the way back to a list. */
  above?: ReactNode;
  scrollRef?: React.Ref<HTMLDivElement>;
  children: ReactNode;
}

/**
 * One screen frame: a large title, optional actions, a shared width and padding.
 * The window toolbar shows the title only after this one scrolls away.
 */
export function ScreenFrame({
  title,
  active = true,
  onBack,
  actions,
  width = 1040,
  layout = "document",
  fill = false,
  hideTitle = false,
  column = false,
  footer,
  above,
  scrollRef,
  children,
}: FrameProps) {
  const chrome = useContext(ChromeApiContext);
  const headRef = useRef<HTMLHeadingElement>(null);
  const scrollerRef = useRef<HTMLDivElement>(null);
  const onBackRef = useRef(onBack);
  onBackRef.current = onBack;

  useEffect(() => {
    if (!active || !chrome) return;
    chrome.setBack(onBack ? () => onBackRef.current?.() : null);
    return () => chrome.setBack(null);
  }, [active, chrome, onBack]);

  useEffect(() => {
    if (!active || !chrome) return;
    const node = headRef.current;
    if (!node || layout === "workspace") {
      chrome.setCompactTitle(null);
      return;
    }
    const observer = new IntersectionObserver(
      ([entry]) => chrome.setCompactTitle(entry?.isIntersecting ? null : title),
      { threshold: 0.6 },
    );
    observer.observe(node);
    chrome.setCompactTitle(null);
    return () => observer.disconnect();
  }, [active, chrome, layout, title]);

  useEffect(() => {
    if (!active || !onBack) return;
    const onKey = (event: globalThis.KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key === "[") {
        event.preventDefault();
        onBackRef.current?.();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [active, onBack]);

  const header = hideTitle ? null : (
    <Box sx={{ display: "flex", alignItems: "flex-end", gap: 1.5, mb: 2.5 }}>
      <Typography
        component="h1"
        ref={headRef}
        sx={{
          fontFamily: "var(--oh-font-display)",
          fontSize: fill ? typeScale.title2 : typeScale.large,
          fontWeight: 600,
          letterSpacing: "-0.022em",
          lineHeight: 1.1,
          flex: 1,
          minWidth: 0,
        }}
      >
        {title}
      </Typography>
      {actions}
    </Box>
  );

  if (layout === "workspace") {
    return (
      <Box sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
        <Box
          sx={
            fill
              ? { width: "100%", px: 3, pt: 3, flexShrink: 0 }
              : { maxWidth: width, width: "100%", mx: "auto", px: 5, pt: 4.5, flexShrink: 0 }
          }
        >
          {header}
        </Box>
        <Box sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>{children}</Box>
        {footer}
      </Box>
    );
  }

  return (
    <Box sx={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
      <Box ref={scrollRef ?? scrollerRef} sx={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
        <Box
          sx={
            fill
              ? { width: "100%", px: 2.5, pt: 2.5, pb: footer ? 2 : 6 }
              : column
                ? { maxWidth: CHAT_COLUMN + 2 * 24, mx: "auto", px: 3, pt: 4.5, pb: footer ? 3 : 8 }
                : { maxWidth: width, mx: "auto", px: 5, pt: 4.5, pb: footer ? 3 : 8 }
          }
        >
          {above}
          {header}
          {children}
        </Box>
      </Box>
      {footer}
    </Box>
  );
}

/**
 * The chat's footer column: cards above the composer (goal, plan, changes)
 * line up with the composer instead of spanning the window.
 */
export const CHAT_COLUMN = layout.chat;

export function FooterColumn({ children }: { children: ReactNode }) {
  return (
    <Box sx={{ px: 3, flexShrink: 0 }}>
      <Box
        data-testid="footer-column"
        sx={{
          maxWidth: CHAT_COLUMN,
          mx: "auto",
          // The cards keep their own side margins elsewhere; here the column sets them.
          "& > .MuiBox-root": { mx: 0 },
        }}
      >
        {children}
      </Box>
    </Box>
  );
}

/** Keep a visited screen mounted so leaving it does not throw its state away. */
export function SectionHost({ active, children }: { active: boolean; children: ReactNode }) {
  const [mounted, setMounted] = useState(active);
  useEffect(() => {
    if (active) setMounted(true);
  }, [active]);
  if (!mounted) return null;
  return (
    <div
      hidden={!active}
      aria-hidden={!active}
      inert={!active ? true : undefined}
      style={{
        display: active ? "flex" : "none",
        flex: 1,
        minWidth: 0,
        minHeight: 0,
        flexDirection: "column",
      }}
    >
      {children}
    </div>
  );
}

export function TabBar<T extends string>({
  label,
  value,
  options,
  onChange,
  panelId,
}: {
  label: string;
  value: T;
  options: { id: T; label: string }[];
  onChange: (id: T) => void;
  panelId?: string;
}) {
  const generated = useId();
  const controls = panelId ?? generated;
  const selected = Math.max(0, options.findIndex((option) => option.id === value));
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const next = rovingIndex(selected, options.length, event.key);
    if (next == null) return;
    event.preventDefault();
    onChange(options[next].id);
    const tabs = event.currentTarget.querySelectorAll<HTMLElement>('[role="tab"]');
    tabs[next]?.focus();
  };
  return (
    <Box
      role="tablist"
      aria-label={label}
      onKeyDown={onKeyDown}
      sx={{ display: "inline-flex", p: 0.35, borderRadius: "999px", bgcolor: "var(--oh-fill)", gap: 0.25 }}
    >
      {options.map((option) => {
        const on = option.id === value;
        return (
          <Box
            key={option.id}
            component="button"
            type="button"
            role="tab"
            id={`${controls}-tab-${option.id}`}
            aria-selected={on}
            aria-controls={controls}
            tabIndex={on ? 0 : -1}
            onClick={() => onChange(option.id)}
            sx={{
              border: 0,
              cursor: "pointer",
              font: "inherit",
              fontSize: 15,
              fontWeight: 600,
              px: 1.4,
              py: 0.55,
              borderRadius: "999px",
              color: on ? "var(--oh-label)" : "var(--oh-label-2)",
              bgcolor: on ? "var(--oh-elevated)" : "transparent",
              boxShadow: on ? "var(--oh-shadow-card)" : "none",
            }}
          >
            {option.label}
          </Box>
        );
      })}
    </Box>
  );
}

export function TabPanel({ id, labelledBy, children }: { id: string; labelledBy: string; children: ReactNode }) {
  return (
    <Box role="tabpanel" id={id} aria-labelledby={labelledBy} sx={{ display: "flex", flexDirection: "column", flex: 1, minHeight: 0 }}>
      {children}
    </Box>
  );
}

/** A quiet selected row: tinted fill and a check, never a solid accent pill. */
export function ChoiceRow({
  selected,
  title,
  detail,
  meta,
  onClick,
  mark,
}: {
  selected: boolean;
  title: string;
  detail?: string;
  meta?: string;
  onClick: () => void;
  mark?: ModelMark;
}) {
  return (
    <Box
      component="button"
      type="button"
      aria-pressed={selected}
      onClick={onClick}
      sx={{
        display: "flex",
        alignItems: "flex-start",
        gap: 1.25,
        width: "100%",
        textAlign: "left",
        border: 0,
        cursor: "pointer",
        font: "inherit",
        color: "inherit",
        px: 1.25,
        py: 0.9,
        borderRadius: "10px",
        bgcolor: selected ? "var(--oh-accent-soft)" : "transparent",
        "&:hover": { bgcolor: selected ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
      }}
    >
      <Box sx={{ width: 16, height: 18, display: "grid", placeItems: "center", color: "var(--oh-accent)", flexShrink: 0 }}>
        {selected ? <CheckIcon sx={{ fontSize: 18 }} /> : mark ? <MarkGlyph mark={mark} /> : null}
      </Box>
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Typography sx={{ fontSize: 15, fontWeight: 600, lineHeight: 1.35 }}>{title}</Typography>
        {detail && (
          <Typography sx={{ fontSize: 13, lineHeight: 1.4, color: "var(--oh-label-2)", mt: 0.15 }}>{detail}</Typography>
        )}
      </Box>
      {meta && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums", flexShrink: 0 }}>
          {meta}
        </Typography>
      )}
    </Box>
  );
}

/** A dotted term that opens its definition where the word is. */
export function Term({
  explainer,
  children,
}: {
  explainer: Explainer | undefined;
  children: ReactNode;
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  if (!explainer) return <>{children}</>;
  return (
    <>
      <Box
        component="button"
        type="button"
        aria-expanded={anchor ? true : false}
        aria-label={`${explainer.title}. Show definition`}
        onClick={(event) => {
          event.stopPropagation();
          setAnchor(event.currentTarget);
        }}
        sx={{
          border: 0,
          p: 0,
          m: 0,
          font: "inherit",
          color: "inherit",
          bgcolor: "transparent",
          borderBottom: "1px dotted var(--oh-label-2)",
          cursor: "pointer",
          lineHeight: "inherit",
        }}
      >
        {children}
      </Box>
      <Popover
        open={!!anchor}
        anchorEl={anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: "bottom", horizontal: "left" }}
        transformOrigin={{ vertical: "top", horizontal: "left" }}
        slotProps={{ paper: { sx: { mt: 0.75, maxWidth: 320 } } }}
      >
        <Box sx={{ p: 1.5 }}>
          <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{explainer.title}</Typography>
          <Typography sx={{ mt: 0.5, fontSize: 15, lineHeight: 1.45, color: "var(--oh-label-2)" }}>{explainer.body}</Typography>
        </Box>
      </Popover>
    </>
  );
}

export function findExplainer(items: Explainer[], id: string): Explainer | undefined {
  return items.find((item) => item.id === id);
}

export function BackButton({ onClick }: { onClick: () => void }) {
  return (
    <Box
      component="button"
      type="button"
      onClick={onClick}
      aria-label="Back"
      sx={{
        display: "inline-flex",
        alignItems: "center",
        gap: 0.4,
        border: 0,
        bgcolor: "transparent",
        color: "var(--oh-accent)",
        font: "inherit",
        fontSize: 15,
        fontWeight: 500,
        cursor: "pointer",
        px: 0.5,
        py: 0.25,
        borderRadius: "6px",
        "&:hover": { bgcolor: "var(--oh-fill)" },
      }}
    >
      <ArrowBackIcon sx={{ fontSize: 18 }} />
      Back
    </Box>
  );
}
