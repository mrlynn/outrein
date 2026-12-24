import { useState } from "react";
import { Box, ButtonBase, Menu, MenuItem, Tooltip, Typography } from "@mui/material";
import AddIcon from "@mui/icons-material/AddRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import type { Profile } from "../api";
import { AssistantBird } from "../art/AssistantBird";
import { aboutLine } from "../ui/assistants";
import { ComposerModelButton } from "./Composer";

const PIP_LINE = "Helps with anything";

/** The assistants standing on Home's composer, beside whoever you're talking to. Null is Pip. */
export function AssistantPerch({
  birds,
  onPick,
  onNew,
}: {
  birds: (Profile | null)[];
  onPick: (id: string | null) => void;
  onNew: () => void;
}) {
  const focus = { "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } };
  return (
    <Box role="group" aria-label="Assistants" sx={{ display: "flex", alignItems: "flex-end", gap: 0.25, minWidth: 0 }}>
      {birds.map((p) => {
        const name = p?.name ?? "Pip";
        return (
          <Tooltip key={p?.id ?? "pip"} title={p ? aboutLine(p) : PIP_LINE}>
            <ButtonBase
              onClick={() => onPick(p?.id ?? null)}
              aria-label={`Talk to ${name}`}
              sx={{
                display: "flex",
                flexDirection: "column",
                gap: 0.25,
                width: 64,
                flexShrink: 1,
                minWidth: 46,
                borderRadius: "10px",
                fontFamily: "inherit",
                fontSize: 13,
                fontWeight: 500,
                lineHeight: 1.3,
                color: "var(--oh-label-2)",
                "& > :last-child": { transition: "transform 160ms", transformOrigin: "50% 100%" },
                "&:hover": { color: "var(--oh-label)" },
                "&:hover > :last-child": { transform: "translateY(-3px)" },
                "@media (prefers-reduced-motion: reduce)": { "&:hover > :last-child": { transform: "none" } },
                ...focus,
              }}
            >
              <Box component="span" sx={{ maxWidth: "100%", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {name}
              </Box>
              <AssistantBird who={p} size={46} />
            </ButtonBase>
          </Tooltip>
        );
      })}
      <Tooltip title="New assistant">
        <ButtonBase
          onClick={onNew}
          aria-label="New assistant"
          sx={{ width: 32, height: 32, mb: 1.25, flexShrink: 0, borderRadius: "10px", color: "var(--oh-label-3)", "&:hover": { color: "var(--oh-label)", bgcolor: "var(--oh-fill)" }, ...focus }}
        >
          <AddIcon sx={{ fontSize: 20 }} />
        </ButtonBase>
      </Tooltip>
    </Box>
  );
}

/** Who you're talking to, in the composer, with everyone else a click away. */
export function AssistantButton({
  profiles,
  current,
  disabled,
  onPick,
  onNew,
  onEdit,
  onLibrary,
}: {
  profiles: Profile[];
  current: Profile | null;
  disabled?: boolean;
  onPick: (id: string | null) => void;
  onNew: () => void;
  onEdit: (id: string | null) => void;
  /** Opens an assistant's own files. */
  onLibrary?: (id: string) => void;
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const close = (then: () => void) => () => {
    setAnchor(null);
    then();
  };
  const name = current?.name ?? "Pip";
  return (
    <>
      <ComposerModelButton name={name} label={`Assistant: ${name}. Choose assistant`} strong disabled={disabled} onClick={setAnchor} />
      <Menu
        anchorEl={anchor}
        open={!!anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: "top", horizontal: "left" }}
        transformOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{ paper: { sx: { width: 360, maxHeight: 480 } } }}
      >
        {[null, ...profiles].map((p) => {
          const on = (p?.id ?? null) === (current?.id ?? null);
          const line = p ? aboutLine(p) : PIP_LINE;
          return (
            <MenuItem key={p?.id ?? "pip"} selected={on} onClick={close(() => onPick(p?.id ?? null))} sx={{ gap: 1.25, py: 0.5 }}>
              <AssistantBird who={p} size={36} />
              <Box sx={{ flex: 1, minWidth: 0 }}>
                <Typography noWrap sx={{ fontSize: 15, fontWeight: 600, lineHeight: 1.3 }}>
                  {p?.name ?? "Pip"}
                </Typography>
                {line && (
                  <Typography noWrap sx={{ fontSize: 13, lineHeight: 1.3, color: "var(--oh-label-2)" }}>
                    {line}
                  </Typography>
                )}
              </Box>
              {on && <CheckIcon sx={{ fontSize: 17 }} />}
            </MenuItem>
          );
        })}
        <Box key="sep" role="separator" sx={{ my: 0.5, borderTop: "0.5px solid var(--oh-separator)" }} />
        <MenuItem onClick={close(onNew)}>New assistant…</MenuItem>
        {current && onLibrary && <MenuItem onClick={close(() => onLibrary(current.id))}>{current.name}'s library…</MenuItem>}
        <MenuItem onClick={close(() => onEdit(current?.id ?? null))}>{current ? `Edit ${current.name}…` : "Manage assistants…"}</MenuItem>
      </Menu>
    </>
  );
}
