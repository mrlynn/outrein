import { useEffect, useState } from "react";
import { createTheme } from "@mui/material/styles";
import { motion, radius, typeScale } from "./design/tokens";

const font = "-apple-system, BlinkMacSystemFont, 'SF Pro Text', 'Helvetica Neue', sans-serif";
export const FALLBACK_ACCENT = "#007aff";

/** The engraved look's evergreen ink, per scheme (see docs/plan-engraved-look.md). */
export const BRAND_ACCENT = { light: "#047a62", dark: "#5cc4a6" } as const;

/** localStorage key for Settings › General › "Use the macOS accent color". */
export const SYSTEM_ACCENT_KEY = "outrein.systemAccent";
/** Fired on window when that setting changes, so the theme rebuilds without a restart. */
export const ACCENT_EVENT = "oh-accent-change";

export function usesSystemAccent(): boolean {
  return localStorage.getItem(SYSTEM_ACCENT_KEY) === "true";
}

export function setUsesSystemAccent(on: boolean) {
  localStorage.setItem(SYSTEM_ACCENT_KEY, String(on));
  window.dispatchEvent(new Event(ACCENT_EVENT));
}

/**
 * Reads the macOS accent colour (System Settings › Appearance) through WebKit's
 * system colour keyword, so the app's highlights match the rest of the Mac.
 */
export function systemAccent(): string {
  const probe = document.createElement("span");
  for (const keyword of ["-apple-system-control-accent", "AccentColor"]) {
    probe.style.color = "";
    probe.style.color = keyword;
    if (!probe.style.color) continue;
    document.body.appendChild(probe);
    const rgb = getComputedStyle(probe).color;
    probe.remove();
    const m = rgb.match(/\d+(\.\d+)?/g);
    if (m && m.length >= 3) {
      return "#" + m.slice(0, 3).map((v) => Math.round(Number(v)).toString(16).padStart(2, "0")).join("");
    }
  }
  return FALLBACK_ACCENT;
}

/** Settings › General › Appearance: follow macOS, or always light, or always dark. */
export type Appearance = "system" | "light" | "dark";
/** localStorage key for the Appearance setting. index.html reads it too, before first paint. */
export const APPEARANCE_KEY = "outrein.appearance";
/** Fired on window when the Appearance setting changes in this window. */
export const APPEARANCE_EVENT = "oh-appearance-change";

/** A `?scheme=` override in the URL (the preview and screenshots use it), if any. */
export function forcedScheme(): "light" | "dark" | null {
  const forced = new URLSearchParams(window.location.search).get("scheme");
  return forced === "dark" || forced === "light" ? forced : null;
}

export function appearance(): Appearance {
  const stored = localStorage.getItem(APPEARANCE_KEY);
  return stored === "light" || stored === "dark" ? stored : "system";
}

export function setAppearance(next: Appearance) {
  if (next === "system") localStorage.removeItem(APPEARANCE_KEY);
  else localStorage.setItem(APPEARANCE_KEY, next);
  window.dispatchEvent(new Event(APPEARANCE_EVENT));
}

/** Calls `onChange` when the Appearance setting changes here or in another window (the Quick Ask panel). */
export function onAppearanceChange(onChange: () => void): () => void {
  const onStorage = (e: StorageEvent) => {
    if (e.key === APPEARANCE_KEY || e.key === null) onChange();
  };
  window.addEventListener(APPEARANCE_EVENT, onChange);
  window.addEventListener("storage", onStorage);
  return () => {
    window.removeEventListener(APPEARANCE_EVENT, onChange);
    window.removeEventListener("storage", onStorage);
  };
}

/** The Appearance setting, kept current as it changes. */
export function useAppearance(): Appearance {
  const [value, setValue] = useState(appearance);
  useEffect(() => onAppearanceChange(() => setValue(appearance())), []);
  return value;
}

/** Light or dark for this load: a `?scheme=` override, then the Appearance setting, then macOS. */
export function initialScheme(): "light" | "dark" {
  const forced = forcedScheme();
  if (forced) return forced;
  const chosen = appearance();
  if (chosen !== "system") return chosen;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

/**
 * The app theme. With no `accent`, the brand green is used (the stylesheet sets
 * --oh-accent per scheme); with one, it overrides --oh-accent in both schemes.
 */
export function makeTheme(accent?: string | null) {
  const root = document.documentElement.style;
  if (accent) {
    root.setProperty("--oh-accent", accent);
    root.setProperty("--oh-on-accent", "#ffffff");
  } else {
    root.removeProperty("--oh-accent");
    root.removeProperty("--oh-on-accent");
  }
  return createTheme({
    defaultColorScheme: initialScheme(),
    cssVariables: { colorSchemeSelector: "data-oh-scheme" },
    colorSchemes: {
      light: {
        palette: {
          primary: { main: accent ?? BRAND_ACCENT.light, contrastText: "#ffffff" },
          success: { main: "#1f9d55" },
          warning: { main: "#c27c0e" },
          error: { main: "#c4413a" },
          background: { default: "#f4f9f9", paper: "#ffffff" },
          text: { primary: "#0f1d24", secondary: "#4b5e63", disabled: "#8a9a9e" },
          divider: "#d5dfdf",
        },
      },
      dark: {
        palette: {
          primary: { main: accent ?? BRAND_ACCENT.dark, contrastText: accent ? "#ffffff" : "#06201a" },
          success: { main: "#4cc38a" },
          warning: { main: "#e0a33a" },
          error: { main: "#ef6b62" },
          background: { default: "#0f1817", paper: "#172322" },
          text: { primary: "#e4efec", secondary: "#9fb3af", disabled: "#5f726f" },
          divider: "rgba(200,235,225,0.12)",
        },
      },
    },
    shape: { borderRadius: radius.sm },
    typography: {
      fontFamily: font,
      fontSize: typeScale.body,
      htmlFontSize: 16,
      // The engraved scale (docs/plan-engraved-look.md §2); optical sizing does the rest.
      h1: { fontSize: typeScale.display, fontWeight: 500, lineHeight: 1.1, letterSpacing: -0.4 },
      h4: { fontSize: typeScale.title1, fontWeight: 600, letterSpacing: -0.2 },
      h5: { fontSize: typeScale.title2, fontWeight: 600, lineHeight: 1.25 },
      h6: { fontSize: typeScale.title3, fontWeight: 600, lineHeight: 1.3 },
      subtitle1: { fontSize: typeScale.body, fontWeight: 600 },
      subtitle2: { fontSize: 12.5, fontWeight: 600 },
      body1: { fontSize: typeScale.body, lineHeight: 1.5 },
      body2: { fontSize: typeScale.small, lineHeight: 1.45 },
      caption: { fontSize: typeScale.caption },
      overline: { fontSize: 11.5, fontWeight: 600, letterSpacing: "0.12em", lineHeight: 1.2, fontVariantCaps: "all-small-caps" },
      button: { fontSize: 14, fontWeight: 500, textTransform: "none" },
    },
    transitions: {
      easing: { easeOut: motion.easeOut },
      duration: { shortest: motion.shortest, shorter: motion.shorter, short: motion.short, standard: motion.standard },
    },
    components: {
      MuiButtonBase: { defaultProps: { disableRipple: true } },
      MuiButton: {
        defaultProps: { disableElevation: true, size: "small" },
        styleOverrides: {
          root: {
            borderRadius: radius.sm,
            padding: "4px 14px",
            minHeight: 30,
            minWidth: 0,
            lineHeight: 1.3,
            fontWeight: 500,
          },
          contained: {
            color: "var(--oh-on-accent)",
            boxShadow: "inset 0 1px 0 rgba(255,255,255,0.18), 0 1px 2px rgba(8,40,32,0.18)",
            "&:active": { filter: "brightness(0.92)" },
          },
          outlined: {
            border: "none",
            backgroundColor: "var(--oh-elevated)",
            color: "var(--oh-label)",
            boxShadow: "0 0 0 1px var(--oh-separator), 0 1px 2px rgba(15,40,35,0.06)",
            "&:hover": { border: "none", backgroundColor: "var(--oh-elevated)" },
            "&:active": { backgroundColor: "var(--oh-fill-2)" },
          },
          text: { "&:hover": { backgroundColor: "var(--oh-fill)" } },
        },
      },
      MuiIconButton: {
        styleOverrides: {
          root: {
            borderRadius: 8,
            color: "var(--oh-label-2)",
            padding: 5,
            "&:hover": { backgroundColor: "var(--oh-fill)", color: "var(--oh-label)" },
            "&:active": { backgroundColor: "var(--oh-fill-2)" },
          },
        },
      },
      MuiSvgIcon: { styleOverrides: { fontSizeSmall: { fontSize: 18 } } },
      MuiTooltip: {
        defaultProps: { enterDelay: 700, enterNextDelay: 300, disableInteractive: true },
        styleOverrides: {
          tooltip: {
            fontSize: 12.5,
            fontWeight: 400,
            padding: "4px 8px",
            borderRadius: 7,
            color: "var(--oh-label)",
            backgroundColor: "var(--oh-elevated)",
            boxShadow: "var(--oh-shadow-pop)",
          },
        },
      },
      MuiPaper: { styleOverrides: { root: { backgroundImage: "none" } } },
      MuiPopover: {
        styleOverrides: {
          paper: {
            borderRadius: 12,
            backgroundColor: "var(--oh-menu)",
            backdropFilter: "blur(30px) saturate(180%)",
            WebkitBackdropFilter: "blur(30px) saturate(180%)",
            boxShadow: "var(--oh-shadow-pop)",
          },
        },
      },
      MuiMenu: {
        defaultProps: { transitionDuration: { enter: 120, exit: 80 } },
        styleOverrides: { list: { padding: 5 } },
      },
      MuiMenuItem: {
        styleOverrides: {
          root: {
            fontSize: 14,
            minHeight: 30,
            padding: "4px 10px",
            borderRadius: 7,
            "&:hover, &.Mui-focusVisible": { backgroundColor: "var(--oh-accent-soft)", color: "var(--oh-label)" },
            "&.Mui-selected, &.Mui-selected:hover": { backgroundColor: "transparent" },
            "&.Mui-selected:hover": { backgroundColor: "var(--oh-accent-soft)" },
          },
        },
      },
      MuiListSubheader: {
        styleOverrides: {
          root: {
            fontSize: 11.5,
            fontWeight: 600,
            letterSpacing: "0.12em",
            fontVariantCaps: "all-small-caps",
            lineHeight: "24px",
            padding: "4px 10px 0",
            color: "var(--oh-label-2)",
            background: "transparent",
          },
        },
      },
      MuiDivider: { styleOverrides: { root: { borderColor: "var(--oh-separator)" } } },
      MuiDialog: {
        styleOverrides: {
          paper: {
            borderRadius: 16,
            backgroundColor: "var(--oh-content)",
            boxShadow: "var(--oh-shadow-pop)",
            animation: "oh-sheet 220ms cubic-bezier(0.2, 0.9, 0.3, 1)",
          },
        },
      },
      MuiDialogTitle: { styleOverrides: { root: { fontSize: 19, fontWeight: 600, padding: "18px 22px 8px" } } },
      MuiDialogActions: { styleOverrides: { root: { padding: "12px 20px 16px" } } },
      MuiBackdrop: { styleOverrides: { root: { backgroundColor: "rgba(8,30,26,0.22)", "&.MuiBackdrop-invisible": { backgroundColor: "transparent" } } } },
      // Mac forms put a plain label above each field instead of a floating one.
      MuiTextField: { defaultProps: { slotProps: { inputLabel: { shrink: true } } } },
      MuiInputLabel: {
        styleOverrides: {
          root: {
            position: "static !important" as "static",
            transform: "none !important",
            maxWidth: "none",
            marginBottom: 4,
            fontSize: 13,
            fontWeight: 600,
            lineHeight: 1.4,
            color: "var(--oh-label-2)",
            "&.Mui-focused": { color: "var(--oh-label-2)" },
            "&.Mui-disabled": { color: "var(--oh-label-3)" },
          },
        },
      },
      MuiFormHelperText: {
        styleOverrides: { root: { marginLeft: 0, marginRight: 0, marginTop: 4, fontSize: 12, color: "var(--oh-label-2)" } },
      },
      MuiOutlinedInput: {
        styleOverrides: {
          notchedOutline: { top: 0, "& legend": { display: "none" } },
          multiline: { padding: "6px 8px", "& textarea": { padding: 0 } },
          root: {
            borderRadius: 8,
            backgroundColor: "var(--oh-elevated)",
            "& .MuiOutlinedInput-notchedOutline": { borderColor: "var(--oh-separator)" },
            "&:hover .MuiOutlinedInput-notchedOutline": { borderColor: "var(--oh-label-3)" },
            "&.Mui-focused .MuiOutlinedInput-notchedOutline": {
              borderColor: "var(--oh-accent)",
              borderWidth: 1,
              boxShadow: "0 0 0 3px var(--oh-accent-ring)",
            },
          },
          input: { padding: "6px 10px" },
        },
      },
      MuiSelect: { styleOverrides: { select: { minHeight: 0 } } },
      MuiSwitch: {
        styleOverrides: {
          root: { width: 38, height: 22, padding: 0, margin: 6 },
          switchBase: {
            padding: 2,
            "&.Mui-checked": { transform: "translateX(16px)", color: "#ffffff" },
            "&.Mui-checked + .MuiSwitch-track": { backgroundColor: "var(--oh-accent)", opacity: 1 },
          },
          thumb: { width: 18, height: 18, boxShadow: "0 1px 2px rgba(0,0,0,0.3)" },
          track: { borderRadius: 11, backgroundColor: "var(--oh-fill-2)", opacity: 1 },
        },
      },
      MuiChip: { styleOverrides: { root: { borderRadius: radius.sm, fontSize: typeScale.small, height: 30 } } },
      MuiAlert: {
        styleOverrides: {
          root: { borderRadius: 10, fontSize: 13, alignItems: "center" },
        },
      },
      MuiTableCell: { styleOverrides: { root: { borderColor: "var(--oh-separator)", fontSize: 13, padding: "7px 10px", fontVariantNumeric: "tabular-nums" } } },
      MuiTab: { styleOverrides: { root: { textTransform: "none", minHeight: 0 } } },
    },
  });
}
