import { Box, Paper, Typography } from "@mui/material";

const mono = { fontFamily: "ui-monospace, SFMono-Regular, Menlo, monospace" };

/** Shown when the UI is opened in a plain browser, where the Rust core isn't available. */
export function NotInTauri() {
  return (
    <Box sx={{ height: "100vh", display: "grid", placeItems: "center", p: 3 }}>
      <Paper variant="outlined" sx={{ p: 4, maxWidth: 520 }}>
        <Typography variant="h5" gutterBottom>
          Open OpenHarness in its app window
        </Typography>
        <Typography sx={{ mb: 2 }}>
          This page is the app's interface running in a web browser. Models, tools and storage live in the app's
          native core, which only exists inside the OpenHarness window.
        </Typography>
        <Typography sx={{ mb: 1 }}>From the project folder, run:</Typography>
        <Box component="pre" sx={{ ...mono, p: 1.5, borderRadius: 1, bgcolor: "action.hover", m: 0 }}>
          npm run tauri dev
        </Box>
        <Typography variant="body2" color="text.secondary" sx={{ mt: 2 }}>
          <span style={mono}>npm run dev</span> starts only the web part, which is why you're seeing this.
        </Typography>
      </Paper>
    </Box>
  );
}
