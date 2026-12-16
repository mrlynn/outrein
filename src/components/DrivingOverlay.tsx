import { useEffect, useState } from "react";
import { Box } from "@mui/material";

declare global {
  interface Window {
    /** The backend renames the app when the agent moves to another one. */
    __ohOverlay?: (app: string) => void;
  }
}

/**
 * The click-through window drawn around an app while the agent uses it: an
 * accent frame, and a label below saying how to stop.
 */
export function DrivingOverlay() {
  const [app, setApp] = useState(() => new URLSearchParams(window.location.search).get("app") ?? "an app");

  useEffect(() => {
    for (const el of [document.documentElement, document.body]) {
      el.style.setProperty("background", "transparent", "important");
    }
    window.__ohOverlay = setApp;
    return () => {
      delete window.__ohOverlay;
    };
  }, []);

  return (
    <Box sx={{ position: "fixed", inset: 0, pointerEvents: "none", display: "flex", flexDirection: "column" }}>
      <Box
        sx={{
          flex: 1,
          m: "4px",
          borderRadius: "12px",
          border: "3px solid var(--oh-accent)",
          boxShadow: "0 0 0 1px rgba(255,255,255,0.5), 0 0 18px 2px var(--oh-accent)",
          animation: "oh-drive 2.4s ease-in-out infinite",
          "@keyframes oh-drive": { "0%, 100%": { opacity: 1 }, "50%": { opacity: 0.55 } },
        }}
      />
      <Box sx={{ height: 36, display: "flex", justifyContent: "center", alignItems: "center" }}>
        <Box
          role="status"
          sx={{
            px: 1.75,
            py: 0.5,
            borderRadius: 999,
            fontSize: 13,
            fontWeight: 600,
            color: "var(--oh-on-accent)",
            bgcolor: "var(--oh-accent)",
            boxShadow: "0 2px 10px rgba(0,0,0,0.25)",
            whiteSpace: "nowrap",
          }}
        >
          OpenHarness is using {app} · Esc to stop
        </Box>
      </Box>
    </Box>
  );
}
