import { SecretFlight } from "./flight/SecretFlight";
import { PipInk } from "./art/pip/PipInk";
import { AssistantInks } from "./art/AssistantBird";
import { PipProvider } from "./art/PipPreferences";
import { usePlatesLiving, useLowPower } from "./art/plates";
import "./art/pipMotion.css";
import React, { Component, useEffect, useMemo, useState, type ErrorInfo, type ReactNode } from "react";
import ReactDOM from "react-dom/client";
import { CssBaseline, ThemeProvider, useColorScheme } from "@mui/material";
import { isTauri } from "@tauri-apps/api/core";
import App from "./App";
import { NotInTauri } from "./components/NotInTauri";
import { PreviewApp } from "./preview";
import { QuickAsk } from "./components/QuickAsk";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { setTheme as setNativeTheme } from "@tauri-apps/api/app";
import {
  ACCENT_EVENT,
  appearance,
  forcedScheme,
  initialScheme,
  makeTheme,
  onAppearanceChange,
  systemAccent,
  usesSystemAccent,
} from "./theme";
import { ChromeProvider } from "./components/frame";
import { DrivingOverlay } from "./components/DrivingOverlay";
import { FeaturesProvider } from "./features";
import "@fontsource-variable/source-serif-4/opsz.css";
import "./styles/native.css";
import { installExternalLinks } from "./ui/externalLinks";
import { preloadLand } from "./art/landCache";
import { takeInterface } from "./backup/interface";

if (isTauri()) {
  document.documentElement.classList.add("native");
  installExternalLinks();
}
const quickPanel = isTauri() && getCurrentWindow().label === "quick";
const drivingOverlay = new URLSearchParams(window.location.search).get("overlay") === "1";
if (quickPanel) document.documentElement.classList.add("quick-panel");
// Home's long plate takes a moment to engrave: start it now, off the main thread.
else if (!drivingOverlay) preloadLand();
const scheme = initialScheme();
document.documentElement.setAttribute("data-oh-scheme", scheme);
document.documentElement.style.colorScheme = scheme;
const colorMode = forcedScheme() ?? appearance();

/**
 * Settings › General › Appearance on the native side: the traffic lights, the
 * sidebar material and every window's web view follow it. "System" hands
 * control back to macOS.
 */
function applyNativeAppearance() {
  if (!isTauri()) return;
  const chosen = appearance();
  setNativeTheme(chosen === "system" ? null : chosen).catch(() => {});
}
applyNativeAppearance();

/** Switches light and dark live when the Appearance setting changes, in this window or another. */
function AppearanceSync() {
  const { setMode } = useColorScheme();
  useEffect(
    () =>
      onAppearanceChange(() => {
        applyNativeAppearance();
        if (!forcedScheme()) setMode(appearance());
      }),
    [setMode],
  );
  return null;
}

/** Rebuilds the theme when Settings › General › "Use the macOS accent color" changes. */
function Themed({ children }: { children: ReactNode }) {
  const living = usePlatesLiving();
  const lowPower = useLowPower();
  useEffect(() => {
    const root = document.getElementById("root")!;
    const sync = () => root.toggleAttribute("data-pip-still", !living || lowPower || document.hidden);
    sync();
    document.addEventListener("visibilitychange", sync);
    return () => document.removeEventListener("visibilitychange", sync);
  }, [living, lowPower]);
  const [system, setSystem] = useState(usesSystemAccent);
  useEffect(() => {
    const onChange = () => setSystem(usesSystemAccent());
    window.addEventListener(ACCENT_EVENT, onChange);
    return () => window.removeEventListener(ACCENT_EVENT, onChange);
  }, []);
  const theme = useMemo(() => makeTheme(system ? systemAccent() : null), [system]);
  return (
    <ThemeProvider theme={theme} defaultMode={colorMode} storageManager={null} disableTransitionOnChange>
      <AppearanceSync />
      <PipProvider paused={!living || lowPower}>{children}</PipProvider>
    </ThemeProvider>
  );
}

/** Keeps a render crash from blanking the translucent window. */
class AppErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError(): { failed: boolean } {
    return { failed: true };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error(error, info.componentStack);
  }

  render() {
    if (this.state.failed) {
      return (
        <div style={{ padding: 28, fontFamily: "ui-sans-serif, system-ui, sans-serif", color: "#1d1d1f" }}>
          <p style={{ fontSize: 16, margin: 0 }}>This view could not be shown.</p>
          <p style={{ fontSize: 14, margin: "8px 0 0" }}>Close the window and open the chat again.</p>
        </div>
      );
    }
    return this.props.children;
  }
}

const start = () => ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <Themed>
      <AppErrorBoundary>
      <CssBaseline enableColorScheme />
      <PipInk />
      <AssistantInks />
      {!quickPanel && !drivingOverlay && <SecretFlight />}
      <ChromeProvider>
        {drivingOverlay ? (
          <DrivingOverlay />
        ) : new URLSearchParams(window.location.search).get("preview") === "1" ? (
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
      </AppErrorBoundary>
    </Themed>
  </React.StrictMode>,
);

// After a restore or a fresh start, the window's own choices change with the data.
if (isTauri() && !quickPanel && !drivingOverlay) void takeInterface().then((changed) => (changed ? window.location.reload() : start()));
else start();
