import { createTheme } from "@mui/material/styles";

const font =
  '-apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", system-ui, sans-serif';

/** Follows the macOS light/dark setting via CSS color schemes. */
export const theme = createTheme({
  cssVariables: { colorSchemeSelector: "media" },
  colorSchemes: {
    light: {
      palette: {
        primary: { main: "#0a66d8" },
        background: { default: "#ffffff", paper: "#f5f5f7" },
      },
    },
    dark: {
      palette: {
        primary: { main: "#4c9bff" },
        background: { default: "#1e1e20", paper: "#2a2a2d" },
      },
    },
  },
  shape: { borderRadius: 10 },
  typography: { fontFamily: font, fontSize: 13 },
  components: {
    MuiButton: { defaultProps: { disableElevation: true }, styleOverrides: { root: { textTransform: "none" } } },
    MuiListItemButton: { styleOverrides: { root: { borderRadius: 8 } } },
  },
});
