import React from "react";
import ReactDOM from "react-dom/client";
import { CssBaseline, ThemeProvider } from "@mui/material";
import { isTauri } from "@tauri-apps/api/core";
import App from "./App";
import { NotInTauri } from "./components/NotInTauri";
import { theme } from "./theme";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <ThemeProvider theme={theme}>
      <CssBaseline enableColorScheme />
      {isTauri() ? <App /> : <NotInTauri />}
    </ThemeProvider>
  </React.StrictMode>,
);
