import React, { useEffect, useMemo, useState, type ReactNode } from "react";
import ReactDOM from "react-dom/client";
import { CssBaseline, ThemeProvider } from "@mui/material";
import { isTauri } from "@tauri-apps/api/core";
import App from "./App";
import { NotInTauri } from "./components/NotInTauri";
import { PreviewApp } from "./preview";
import { QuickAsk } from "./components/QuickAsk";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ACCENT_EVENT, initialScheme, makeTheme, systemAccent, usesSystemAccent } from "./theme";
import { ChromeProvider } from "./components/frame";
import { FeaturesProvider } from "./features";
import "@fontsource-variable/source-serif-4/opsz.css";
import "@fontsource-variable/source-serif-4/opsz-italic.css";
import "./styles/native.css";
import { installExternalLinks } from "./ui/externalLinks";

if (isTauri()) {
  document.documentElement.classList.add("native");
  installExternalLinks();
}
const quickPanel = isTauri() && getCurrentWindow().label === "quick";
if (quickPanel) document.documentElement.classList.add("quick-panel");
const scheme = initialScheme();
document.documentElement.setAttribute("data-oh-scheme", scheme);
document.documentElement.style.colorScheme = scheme;
const forcedScheme = new URLSearchParams(window.location.search).get("scheme");
const colorMode = forcedScheme === "dark" || forcedScheme === "light" ? forcedScheme : "system";

/** Rebuilds the theme when Settings › General › "Use the macOS accent color" changes. */
function Themed({ children }: { children: ReactNode }) {
  const [system, setSystem] = useState(usesSystemAccent);
  useEffect(() => {
    const onChange = () => setSystem(usesSystemAccent());
    window.addEventListener(ACCENT_EVENT, onChange);
    return () => window.removeEventListener(ACCENT_EVENT, onChange);
  }, []);
  const theme = useMemo(() => makeTheme(system ? systemAccent() : null), [system]);
  return (
    <ThemeProvider theme={theme} defaultMode={colorMode} storageManager={null} disableTransitionOnChange>
      {children}
    </ThemeProvider>
  );
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Themed>
      <CssBaseline enableColorScheme />
      <ChromeProvider>
        {new URLSearchParams(window.location.search).get("preview") === "1" ? (
          <PreviewApp />
        ) : quickPanel ? (
          <QuickAsk />
        ) : isTauri() ? (
          <FeaturesProvider>
            <App />
          </FeaturesProvider>
        ) : (
          <NotInTauri />
        )}
      </ChromeProvider>
    </Themed>
  </React.StrictMode>,
);
