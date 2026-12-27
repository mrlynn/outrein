import { StrictMode, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import { CssBaseline, StyledEngineProvider, ThemeProvider } from "@mui/material";
import "@fontsource-variable/source-serif-4/opsz.css";
import "../../src/styles/native.css";
import "./mobile.css";
import { PipInk } from "../../src/art/pip/PipInk";
import { AssistantInks } from "../../src/art/AssistantBird";
import { PipProvider } from "../../src/art/PipPreferences";
import { forcedScheme, makeTheme } from "../../src/theme";
import { App } from "./App";
import { isTauri } from "@tauri-apps/api/core";
import { demoLink } from "./link/demo";
import type { Link } from "./link/link";
import { realLink } from "./link/real";
import { LinkContext } from "./link/LinkContext";

function Root({ mac }: { mac: Link | null }) {
  const [touring, setTouring] = useState(!mac);
  startTour = () => setTouring(true);
  const link = useMemo(() => {
    if (!mac) return demoLink();
    return touring ? demoLink({ paired: true, onLeave: () => setTouring(false) }) : mac;
  }, [mac, touring]);
  const [theme] = useState(() => makeTheme());
  return (
    // The phone decides between light and dark, also while the app is open. mobile.css comes after MUI's styles.
    <StyledEngineProvider injectFirst>
    <ThemeProvider theme={theme} defaultMode={forcedScheme() ?? "system"} storageManager={null}>
      <CssBaseline />
      <PipInk />
      <AssistantInks />
      <PipProvider>
        <LinkContext.Provider value={link}>
          <App key={String(touring)} />
        </LinkContext.Provider>
      </PipProvider>
    </ThemeProvider>
    </StyledEngineProvider>
  );
}

let startTour = () => {};
const root = createRoot(document.getElementById("root")!);
// In a browser there is no Mac to reach, so it is always the tour.
void (isTauri() ? realLink({ onTour: () => startTour() }) : Promise.resolve(null)).then((mac) =>
  root.render(<StrictMode><Root mac={mac} /></StrictMode>),
);
