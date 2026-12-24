import { Box, Button, Typography } from "@mui/material";
import { SETUP_ITEMS, hideSetupLater, type SetupId } from "./setupItems";

/** Optional extras on Home, after the first chat. */
export function SetUpLater({
  done,
  onPick,
  onHide,
}: {
  done: Partial<Record<SetupId, boolean>>;
  onPick: (id: SetupId) => void;
  onHide?: () => void;
}) {
  const left = SETUP_ITEMS.filter((i) => !done[i.id]);
  if (left.length === 0) return null;
  return (
    <Box
      component="section"
      aria-label="Set up later"
      sx={{
        mt: 2.5,
        p: 2,
        borderRadius: "16px",
        bgcolor: "var(--oh-elevated)",
        boxShadow: "var(--oh-shadow-card)",
      }}
    >
      <Box sx={{ display: "flex", alignItems: "baseline", justifyContent: "space-between", gap: 2, mb: 1.25 }}>
        <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)" }}>Set up later</Typography>
        <Button
          size="small"
          onClick={() => {
            hideSetupLater();
            onHide?.();
          }}
          sx={{ color: "var(--oh-label-2)", minWidth: 0 }}
        >
          Not now
        </Button>
      </Box>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 0.5 }}>
        {left.map((item) => (
          <Box
            key={item.id}
            component="button"
            type="button"
            onClick={() => onPick(item.id)}
            sx={{
              display: "flex",
              flexDirection: "column",
              alignItems: "flex-start",
              gap: 0.15,
              p: 1.25,
              border: 0,
              borderRadius: "10px",
              bgcolor: "transparent",
              color: "var(--oh-label)",
              font: "inherit",
              textAlign: "left",
              cursor: "pointer",
              "&:hover": { bgcolor: "var(--oh-fill)" },
              "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
            }}
          >
            <Typography sx={{ fontSize: 15, fontWeight: 600 }}>{item.title}</Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{item.line}</Typography>
          </Box>
        ))}
      </Box>
    </Box>
  );
}
