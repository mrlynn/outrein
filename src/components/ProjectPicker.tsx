import { useState } from "react";
import { Box, Divider, ListItemIcon, Menu, MenuItem } from "@mui/material";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import ExpandIcon from "@mui/icons-material/ExpandMoreRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import AddIcon from "@mui/icons-material/AddRounded";
import type { Project } from "../api";

/** Toolbar breadcrumb: the project you are in, and a menu to go to another one. */
export function ProjectPicker({
  projects,
  currentId,
  onOpen,
  onNew,
}: {
  projects: Project[];
  currentId: string | null;
  onOpen: (id: string) => void;
  onNew?: () => void;
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const current = projects.find((p) => p.id === currentId);
  const label = current?.name ?? "No project";
  return (
    <>
      <Box
        component="button"
        type="button"
        onClick={(e: React.MouseEvent<HTMLElement>) => setAnchor(e.currentTarget)}
        aria-haspopup="menu"
        aria-label={`Project: ${label}`}
        sx={{
          display: "flex",
          alignItems: "center",
          gap: 1,
          minWidth: 0,
          maxWidth: 260,
          height: 32,
          px: 1,
          border: 0,
          borderRadius: "8px",
          bgcolor: "transparent",
          color: current ? "var(--oh-label)" : "var(--oh-label-2)",
          font: "inherit",
          fontSize: 16,
          cursor: "pointer",
          "&:hover": { bgcolor: "var(--oh-fill)" },
          "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
        }}
      >
        <FolderIcon sx={{ fontSize: 20, color: "var(--oh-label-2)" }} />
        <Box component="span" sx={{ minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {label}
        </Box>
        <ExpandIcon sx={{ fontSize: 18, color: "var(--oh-label-2)" }} />
      </Box>
      <Menu
        open={!!anchor}
        anchorEl={anchor}
        onClose={() => setAnchor(null)}
        slotProps={{ paper: { sx: { minWidth: 220, maxHeight: 420 } } }}
      >
        {projects.length === 0 && (
          <MenuItem disabled sx={{ color: "var(--oh-label-2)" }}>
            No projects yet
          </MenuItem>
        )}
        {projects.map((p) => (
          <MenuItem
            key={p.id}
            selected={p.id === currentId}
            onClick={() => {
              setAnchor(null);
              onOpen(p.id);
            }}
          >
            <ListItemIcon sx={{ minWidth: 26 }}>
              {p.id === currentId ? <CheckIcon sx={{ fontSize: 17 }} /> : <FolderIcon sx={{ fontSize: 17 }} />}
            </ListItemIcon>
            {p.name}
          </MenuItem>
        ))}
        {onNew && <Divider sx={{ my: 0.5 }} />}
        {onNew && (
          <MenuItem
            onClick={() => {
              setAnchor(null);
              onNew();
            }}
          >
            <ListItemIcon sx={{ minWidth: 26 }}>
              <AddIcon sx={{ fontSize: 17 }} />
            </ListItemIcon>
            New Project…
          </MenuItem>
        )}
      </Menu>
    </>
  );
}
