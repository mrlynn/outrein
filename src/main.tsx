import React from "react";
import ReactDOM from "react-dom/client";
import { CssBaseline, ThemeProvider } from "@mui/material";
import { isTauri } from "@tauri-apps/api/core";
import App from "./App";
import { NotInTauri } from "./components/NotInTauri";
import { PreviewApp } from "./preview";
import { initialScheme, makeTheme, systemAccent } from "./theme";
import { ChromeProvider } from "./components/frame";
import { FeaturesProvider } from "./features";
import "./styles/native.css";

if (isTauri()) document.documentElement.classList.add("native");
const scheme = initialScheme();
document.documentElement.setAttribute("data-oh-scheme", scheme);
document.documentElement.style.colorScheme = scheme;
const theme = makeTheme(systemAccent());
const forcedScheme = new URLSearchParams(window.location.search).get("scheme");
const colorMode = forcedScheme === "dark" || forcedScheme === "light" ? forcedScheme : "system";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ThemeProvider theme={theme} defaultMode={colorMode} storageManager={null} disableTransitionOnChange>
      <CssBaseline enableColorScheme />
      <ChromeProvider>
        {new URLSearchParams(window.location.search).get("preview") === "1" ? (
          <PreviewApp />
        ) : isTauri() ? (
          <FeaturesProvider>
            <App />
          </FeaturesProvider>
        ) : (
          <NotInTauri />
        )}
      </ChromeProvider>
    </ThemeProvider>
  </React.StrictMode>,
);
