import {
  Box,
  Button,
  IconButton,
  List,
  ListItemButton,
  ListItemText,
  Tooltip,
  Typography,
} from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import DeleteOutlineIcon from "@mui/icons-material/DeleteOutlined";
import SettingsOutlinedIcon from "@mui/icons-material/SettingsOutlined";
import type { Conversation } from "../api";

interface Props {
  conversations: Conversation[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onNew: () => void;
  onDelete: (id: string) => void;
  onOpenSettings: () => void;
}

export function Sidebar({ conversations, selectedId, onSelect, onNew, onDelete, onOpenSettings }: Props) {
  return (
    <Box
      component="nav"
      sx={{
        width: 260,
        flexShrink: 0,
        display: "flex",
        flexDirection: "column",
        bgcolor: "background.paper",
        borderRight: 1,
        borderColor: "divider",
      }}
    >
      <Box sx={{ p: 1.5, display: "flex", gap: 1, alignItems: "center" }}>
        <Button fullWidth variant="contained" startIcon={<AddIcon />} onClick={onNew}>
          New chat
        </Button>
        <Tooltip title="Settings">
          <IconButton onClick={onOpenSettings} size="small" aria-label="Settings">
            <SettingsOutlinedIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </Box>
      <List dense sx={{ flex: 1, overflowY: "auto", px: 1 }}>
        {conversations.length === 0 && (
          <Typography variant="body2" color="text.secondary" sx={{ px: 1.5, py: 2 }}>
            No conversations yet.
          </Typography>
        )}
        {conversations.map((c) => (
          <ListItemButton
            key={c.id}
            selected={c.id === selectedId}
            onClick={() => onSelect(c.id)}
            sx={{ "& .del": { opacity: 0 }, "&:hover .del": { opacity: 1 } }}
          >
            <ListItemText
              primary={c.title}
              secondary={c.model ?? undefined}
              slotProps={{ primary: { noWrap: true }, secondary: { noWrap: true } }}
            />
            <IconButton
              className="del"
              size="small"
              aria-label={`Delete ${c.title}`}
              onClick={(e) => {
                e.stopPropagation();
                onDelete(c.id);
              }}
            >
              <DeleteOutlineIcon fontSize="small" />
            </IconButton>
          </ListItemButton>
        ))}
      </List>
    </Box>
  );
}
