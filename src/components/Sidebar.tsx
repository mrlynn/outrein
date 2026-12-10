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
import CompareArrowsIcon from "@mui/icons-material/CompareArrows";
import { modelName, type Conversation } from "../api";

interface Props {
  conversations: Conversation[];
  selectedId: string | null;
  onSelect: (id: string) => void;
  onNew: () => void;
  onDelete: (id: string) => void;
  onOpenSettings: () => void;
  onCompare: () => void;
}

/** Shows each comparison once, labelled with the models it compares. */
function collapseGroups(conversations: Conversation[]) {
  const seen = new Set<string>();
  const out: { conv: Conversation; secondary: string | undefined }[] = [];
  for (const c of conversations) {
    if (!c.compareGroup) {
      out.push({ conv: c, secondary: c.model ? modelName(c.model) : undefined });
      continue;
    }
    if (seen.has(c.compareGroup)) continue;
    seen.add(c.compareGroup);
    const members = conversations.filter((x) => x.compareGroup === c.compareGroup);
    out.push({ conv: c, secondary: members.map((m) => modelName(m.model ?? "?")).join(" vs ") });
  }
  return out;
}

export function Sidebar({ conversations, selectedId, onSelect, onNew, onDelete, onOpenSettings, onCompare }: Props) {
  const selected = conversations.find((c) => c.id === selectedId);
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
        <Tooltip title="Compare two models side by side">
          <IconButton onClick={onCompare} size="small" aria-label="Compare models">
            <CompareArrowsIcon fontSize="small" />
          </IconButton>
        </Tooltip>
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
        {collapseGroups(conversations).map(({ conv: c, secondary }) => (
          <ListItemButton
            key={c.id}
            selected={c.id === selectedId || (!!c.compareGroup && c.compareGroup === selected?.compareGroup)}
            onClick={() => onSelect(c.id)}
            sx={{ "& .del": { opacity: 0 }, "&:hover .del": { opacity: 1 } }}
          >
            {c.compareGroup && <CompareArrowsIcon fontSize="small" color="action" sx={{ mr: 1 }} />}
            <ListItemText
              primary={c.title}
              secondary={secondary}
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
