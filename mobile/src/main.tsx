import { StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { CssBaseline, StyledEngineProvider, ThemeProvider } from "@mui/material";
import "@fontsource-variable/source-serif-4/opsz.css";
import "../../src/styles/native.css";
import "./mobile.css";
import { PipInk } from "../../src/art/pip/PipInk";
import { PipProvider } from "../../src/art/PipPreferences";
import { forcedScheme, makeTheme } from "../../src/theme";
import { App } from "./App";
import { demoLink } from "./link/demo";
import { LinkContext } from "./link/LinkContext";

function Root() {
  const [link] = useState(() => demoLink());
  const [theme] = useState(() => makeTheme());
  return (
    // The phone decides between light and dark, also while the app is open. mobile.css comes after MUI's styles.
    <StyledEngineProvider injectFirst>
    <ThemeProvider theme={theme} defaultMode={forcedScheme() ?? "system"} storageManager={null}>
      <CssBaseline />
      <PipInk />
      <PipProvider>
        <LinkContext.Provider value={link}>
          <App />
        </LinkContext.Provider>
      </PipProvider>
    </ThemeProvider>
    </StyledEngineProvider>
  );
}

createRoot(document.getElementById("root")!).render(<StrictMode><Root /></StrictMode>);
