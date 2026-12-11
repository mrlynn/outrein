import { createTheme } from "@mui/material/styles";

const font = '-apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", sans-serif';
export const FALLBACK_ACCENT = "#007aff";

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

/** Light or dark for this load: a `?scheme=` override, otherwise the system appearance. */
export function initialScheme(): "light" | "dark" {
  const forced = new URLSearchParams(window.location.search).get("scheme");
  if (forced === "dark" || forced === "light") return forced;
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

/** Follows the macOS light/dark setting via CSS colour schemes. */
export function makeTheme(accent: string) {
  document.documentElement.style.setProperty("--oh-accent", accent);
  return createTheme({
    defaultColorScheme: initialScheme(),
    cssVariables: { colorSchemeSelector: "data-oh-scheme" },
    colorSchemes: {
      light: {
        palette: {
          primary: { main: accent },
          success: { main: "#28cd41" },
          warning: { main: "#ff9500" },
          error: { main: "#ff3b30" },
          background: { default: "#ffffff", paper: "#ffffff" },
          text: { primary: "rgba(0,0,0,0.85)", secondary: "rgba(0,0,0,0.55)", disabled: "rgba(0,0,0,0.3)" },
          divider: "rgba(0,0,0,0.1)",
        },
      },
      dark: {
        palette: {
          primary: { main: accent },
          success: { main: "#32d74b" },
          warning: { main: "#ff9f0a" },
          error: { main: "#ff453a" },
          background: { default: "#1e1e1e", paper: "#2b2b2d" },
          text: { primary: "rgba(255,255,255,0.88)", secondary: "rgba(255,255,255,0.55)", disabled: "rgba(255,255,255,0.28)" },
          divider: "rgba(255,255,255,0.1)",
        },
      },
    },
    shape: { borderRadius: 6 },
    typography: {
      fontFamily: font,
      fontSize: 13,
      htmlFontSize: 16,
      // macOS text styles (points == CSS px at 1x)
      h4: { fontSize: 26, fontWeight: 700, letterSpacing: 0.2 },
      h5: { fontSize: 22, fontWeight: 600 },
      h6: { fontSize: 15, fontWeight: 600 },
      subtitle1: { fontSize: 13, fontWeight: 600 },
      subtitle2: { fontSize: 11, fontWeight: 600 },
      body1: { fontSize: 13 },
      body2: { fontSize: 12 },
      caption: { fontSize: 11 },
      button: { fontSize: 13, fontWeight: 500, textTransform: "none" },
    },
    transitions: {
      easing: { easeOut: "cubic-bezier(0.2, 0.9, 0.3, 1)" },
      duration: { shortest: 120, shorter: 160, short: 200, standard: 240 },
    },
    components: {
      MuiButtonBase: { defaultProps: { disableRipple: true } },
      MuiButton: {
        defaultProps: { disableElevation: true, size: "small" },
        styleOverrides: {
          root: {
            borderRadius: 6,
            padding: "3px 12px",
            minHeight: 24,
            minWidth: 0,
            lineHeight: 1.3,
            fontWeight: 500,
          },
          contained: {
            boxShadow: "inset 0 0.5px 0 rgba(255,255,255,0.25), 0 0.5px 1px rgba(0,0,0,0.2)",
            "&:active": { filter: "brightness(0.92)" },
          },
          outlined: {
            border: "none",
            backgroundColor: "var(--oh-elevated)",
            color: "var(--oh-label)",
            boxShadow: "0 0 0 0.5px var(--oh-separator), 0 0.5px 1.5px rgba(0,0,0,0.12)",
            "&:hover": { border: "none", backgroundColor: "var(--oh-elevated)" },
            "&:active": { backgroundColor: "var(--oh-fill-2)" },
          },
          text: { "&:hover": { backgroundColor: "var(--oh-fill)" } },
        },
      },
      MuiIconButton: {
        styleOverrides: {
          root: {
            borderRadius: 6,
            color: "var(--oh-label-2)",
            padding: 5,
            "&:hover": { backgroundColor: "var(--oh-fill)", color: "var(--oh-label)" },
            "&:active": { backgroundColor: "var(--oh-fill-2)" },
          },
        },
      },
      MuiSvgIcon: { styleOverrides: { fontSizeSmall: { fontSize: 17 } } },
      MuiTooltip: {
        defaultProps: { enterDelay: 700, enterNextDelay: 300, disableInteractive: true },
        styleOverrides: {
          tooltip: {
            fontSize: 11,
            fontWeight: 400,
            padding: "3px 7px",
            borderRadius: 5,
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
            borderRadius: 9,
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
            fontSize: 13,
            minHeight: 24,
            padding: "3px 10px",
            borderRadius: 5,
            "&:hover, &.Mui-focusVisible": { backgroundColor: "var(--oh-accent)", color: "#fff" },
            "&:hover .MuiTypography-root, &.Mui-focusVisible .MuiTypography-root, &:hover .MuiListItemIcon-root": {
              color: "rgba(255,255,255,0.85)",
            },
            "&.Mui-selected, &.Mui-selected:hover": { backgroundColor: "transparent" },
            "&.Mui-selected:hover": { backgroundColor: "var(--oh-accent)" },
          },
        },
      },
      MuiListSubheader: {
        styleOverrides: {
          root: {
            fontSize: 11,
            fontWeight: 600,
            lineHeight: "22px",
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
            borderRadius: 12,
            backgroundColor: "var(--oh-content)",
            boxShadow: "var(--oh-shadow-pop)",
            animation: "oh-sheet 220ms cubic-bezier(0.2, 0.9, 0.3, 1)",
          },
        },
      },
      MuiDialogTitle: { styleOverrides: { root: { fontSize: 15, fontWeight: 600, padding: "16px 20px 8px" } } },
      MuiDialogActions: { styleOverrides: { root: { padding: "12px 20px 16px" } } },
      MuiBackdrop: { styleOverrides: { root: { backgroundColor: "rgba(0,0,0,0.18)" } } },
      // Mac forms put a plain label above each field instead of a floating one.
      MuiTextField: { defaultProps: { slotProps: { inputLabel: { shrink: true } } } },
      MuiInputLabel: {
        styleOverrides: {
          root: {
            position: "static !important" as "static",
            transform: "none !important",
            maxWidth: "none",
            marginBottom: 4,
            fontSize: 12,
            fontWeight: 500,
            lineHeight: 1.4,
            color: "var(--oh-label-2)",
            "&.Mui-focused": { color: "var(--oh-label-2)" },
            "&.Mui-disabled": { color: "var(--oh-label-3)" },
          },
        },
      },
      MuiFormHelperText: {
        styleOverrides: { root: { marginLeft: 0, marginRight: 0, marginTop: 4, fontSize: 11, color: "var(--oh-label-2)" } },
      },
      MuiOutlinedInput: {
        styleOverrides: {
          notchedOutline: { top: 0, "& legend": { display: "none" } },
          multiline: { padding: "6px 8px", "& textarea": { padding: 0 } },
          root: {
            borderRadius: 6,
            backgroundColor: "var(--oh-elevated)",
            "& .MuiOutlinedInput-notchedOutline": { borderColor: "var(--oh-separator)" },
            "&:hover .MuiOutlinedInput-notchedOutline": { borderColor: "var(--oh-label-3)" },
            "&.Mui-focused .MuiOutlinedInput-notchedOutline": {
              borderColor: "var(--oh-accent)",
              borderWidth: 1,
              boxShadow: "0 0 0 3px var(--oh-accent-ring)",
            },
          },
          input: { padding: "5px 8px" },
        },
      },
      MuiSelect: { styleOverrides: { select: { minHeight: 0 } } },
      MuiSwitch: {
        styleOverrides: {
          root: { width: 38, height: 22, padding: 0, margin: 6 },
          switchBase: {
            padding: 2,
            "&.Mui-checked": { transform: "translateX(16px)", color: "#fff" },
            "&.Mui-checked + .MuiSwitch-track": { backgroundColor: "var(--oh-accent)", opacity: 1 },
          },
          thumb: { width: 18, height: 18, boxShadow: "0 1px 2px rgba(0,0,0,0.3)" },
          track: { borderRadius: 11, backgroundColor: "var(--oh-fill-2)", opacity: 1 },
        },
      },
      MuiChip: { styleOverrides: { root: { borderRadius: 6, fontSize: 12 } } },
      MuiAlert: {
        styleOverrides: {
          root: { borderRadius: 8, fontSize: 12, alignItems: "center" },
        },
      },
      MuiTableCell: { styleOverrides: { root: { borderColor: "var(--oh-separator)", fontSize: 12, padding: "6px 10px" } } },
      MuiTab: { styleOverrides: { root: { textTransform: "none", minHeight: 0 } } },
    },
  });
}
