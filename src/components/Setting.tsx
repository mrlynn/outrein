import type { ReactNode } from "react";
import { Box, FormControlLabel, Switch, Typography } from "@mui/material";

/** A switch with a title and a line about what it does. */
export function Setting({
  id,
  checked,
  onChange,
  title,
  children,
}: {
  id: string;
  checked: boolean;
  onChange: (on: boolean) => void;
  title: string;
  children: ReactNode;
}) {
  return (
    <FormControlLabel
      sx={{ alignItems: "flex-start", m: 0, gap: 1.5 }}
      control={
        <Switch
          checked={checked}
          onChange={(event) => onChange(event.target.checked)}
          slotProps={{ input: { "aria-describedby": id } }}
        />
      }
      label={
        <Box sx={{ pt: 0.75 }}>
          <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{title}</Typography>
          <Typography id={id} variant="body2" color="text.secondary" sx={{ mt: 0.25, maxWidth: 520 }}>
            {children}
          </Typography>
        </Box>
      }
    />
  );
}
