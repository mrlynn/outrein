"use client";
import { useActionState } from "react";
import { Box, Button, TextField, Typography } from "@mui/material";
import { signIn } from "./actions";

export function SignIn({ ready }: { ready: boolean }) {
  const [error, action, busy] = useActionState(signIn, null);
  return (
    <Box component="main" sx={{ maxWidth: 380, mx: "auto", px: 3, py: { xs: 8, md: 14 } }}>
      <Typography component="h1" sx={{ fontSize: 30, fontWeight: 500, letterSpacing: "-0.015em" }}>
        Usage
      </Typography>
      {ready ? (
        <Box component="form" action={action} sx={{ mt: 3, display: "grid", gap: 2 }}>
          <TextField name="password" type="password" label="Password" autoComplete="current-password" autoFocus required error={!!error} helperText={error ?? " "} />
          <Button type="submit" variant="contained" disabled={busy}>
            Sign in
          </Button>
        </Box>
      ) : (
        <Typography sx={{ mt: 2, color: "var(--oh-label-2)" }}>
          This page is closed. To open it, set <code>ADMIN_PASSWORD</code> to at least 16 characters in the site&apos;s environment variables, and deploy again.
        </Typography>
      )}
    </Box>
  );
}
