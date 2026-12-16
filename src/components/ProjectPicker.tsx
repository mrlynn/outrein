import { useState } from "react";
import { Box, Divider, ListItemIcon, Menu, MenuItem } from "@mui/material";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import ExpandIcon from "@mui/icons-material/ExpandMoreRounded";
import CheckIcon from "@mui/icons-material/CheckRounded";
import AddIcon from "@mui/icons-material/AddRounded";
import OpenIcon from "@mui/icons-material/ArrowOutwardRounded";
import type { Project } from "../api";

/**
 * Toolbar breadcrumb: the project you are in, and a menu to go to another one.
 *
 * On a new chat that has not been sent yet, pass `onChoose`: picking a project
 * then puts the new chat in it (or in none) instead of leaving for its page.
 */
export function ProjectPicker({
  projects,
  currentId,
  onOpen,
  onNew,
  onChoose,
}: {
  projects: Project[];
  currentId: string | null;
  onOpen: (id: string) => void;
  onNew?: () => void;
  onChoose?: (id: string | null) => void;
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
        {onChoose && projects.length > 0 && (
          <MenuItem
            selected={!current}
            onClick={() => {
              setAnchor(null);
              onChoose(null);
            }}
          >
            <ListItemIcon sx={{ minWidth: 26 }}>{!current ? <CheckIcon sx={{ fontSize: 17 }} /> : null}</ListItemIcon>
            No project
          </MenuItem>
        )}
        {projects.map((p) => (
          <MenuItem
            key={p.id}
            selected={p.id === currentId}
            onClick={() => {
              setAnchor(null);
              if (onChoose) onChoose(p.id);
              else onOpen(p.id);
            }}
          >
            <ListItemIcon sx={{ minWidth: 26 }}>
              {p.id === currentId ? <CheckIcon sx={{ fontSize: 17 }} /> : <FolderIcon sx={{ fontSize: 17 }} />}
            </ListItemIcon>
            {p.name}
          </MenuItem>
        ))}
        {onChoose && current && <Divider sx={{ my: 0.5 }} />}
        {onChoose && current && (
          <MenuItem
            onClick={() => {
              setAnchor(null);
              onOpen(current.id);
            }}
          >
            <ListItemIcon sx={{ minWidth: 26 }}>
              <OpenIcon sx={{ fontSize: 17 }} />
            </ListItemIcon>
            Open {current.name}
          </MenuItem>
        )}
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
