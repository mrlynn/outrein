"use client";
import { createTheme } from "@mui/material/styles";

/**
 * Material UI, dressed in the app's engraved look. Colours are the --oh-* tokens in
 * globals.css, so light and dark follow the visitor's system with no flash.
 */
export const theme = createTheme({
  cssVariables: { colorSchemeSelector: "media" },
  colorSchemes: {
    light: { palette: { primary: { main: "#047a62", contrastText: "#fff" }, background: { default: "#f4f9f9", paper: "#ffffff" }, text: { primary: "#0f1d24", secondary: "#4b5e63" } } },
    dark: { palette: { primary: { main: "#5cc4a6", contrastText: "#06201a" }, background: { default: "#0f1817", paper: "#172322" }, text: { primary: "#e4efec", secondary: "#9fb3af" } } },
  },
  shape: { borderRadius: 14 },
  typography: {
    fontFamily: "var(--oh-font-ui)",
    h1: { fontWeight: 500, letterSpacing: "-0.02em", lineHeight: 1.05 },
    h2: { fontWeight: 500, letterSpacing: "-0.015em", lineHeight: 1.1 },
    h3: { fontWeight: 600, letterSpacing: "-0.01em" },
    button: { textTransform: "none", fontWeight: 600, letterSpacing: 0 },
  },
  components: {
    MuiButton: {
      defaultProps: { disableElevation: true },
      styleOverrides: { root: { borderRadius: 999, paddingInline: 22, minHeight: 44, fontSize: 16 } },
    },
  },
});
