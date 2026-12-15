import { useEffect, useState } from "react";
import { Box, Button, IconButton, Tooltip, Typography } from "@mui/material";
import DocIcon from "@mui/icons-material/DescriptionOutlined";
import ImageIcon from "@mui/icons-material/ImageOutlined";
import FinderIcon from "@mui/icons-material/FolderOpenOutlined";
import { api, type LibraryItem } from "../api";
import { formatWhen } from "../ui/format";

const SHOWN = 6;

interface Props {
  projectId: string;
  /** Changes when chats may have made something new. */
  version: string;
  onOpenChat: (id: string) => void;
  /** Fixed items for the preview and tests. */
  fixture?: LibraryItem[];
}

function size(n: number) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${Math.round(n / 1024)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/**
 * What the project's chats and threads made, and what the wiki keeps as
 * sources: the rest of the library besides the files you added.
 */
export function LibraryMade({ projectId, version, onOpenChat, fixture }: Props) {
  const [items, setItems] = useState<LibraryItem[]>(fixture ?? []);
  const [all, setAll] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (fixture) {
      setItems(fixture);
      return;
    }
    let live = true;
    api
      .projectLibrary(projectId)
      .then((i) => live && setItems(i))
      .catch((e: unknown) => live && setError(String(e).replace(/^Error: /, "")));
    return () => {
      live = false;
    };
  }, [projectId, version, fixture]);

  const made = items.filter((i) => i.kind === "made" || i.kind === "image");
  const sources = items.filter((i) => i.kind === "source");
  const shown = all ? made : made.slice(0, SHOWN);
  const open = (i: LibraryItem, reveal: boolean) => {
    if (!i.chatId || !i.path || fixture) return;
    api.openChatFile(i.chatId, i.path, reveal).catch((e: unknown) => setError(String(e).replace(/^Error: /, "")));
  };

  return (
    <Box sx={{ mt: 1.5 }}>
      <Typography component="h3" sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.5 }}>
        Made in this project
      </Typography>
      {made.length === 0 ? (
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", lineHeight: 1.45 }}>
          Files and images that chats write show up here, with the chat that made them.
        </Typography>
      ) : (
        <Box component="ul" aria-label="Made in this project" sx={{ listStyle: "none", m: 0, p: 0 }}>
          {shown.map((i) => {
            const Icon = i.kind === "image" ? ImageIcon : DocIcon;
            return (
              <Box component="li" key={`${i.chatId}:${i.path}`} sx={{ display: "flex", alignItems: "center", gap: 0.75, py: 0.5, borderBottom: "0.5px solid var(--oh-separator)" }}>
                <Icon sx={{ fontSize: 16, color: "var(--oh-label-3)", flexShrink: 0 }} />
                <Box sx={{ flex: 1, minWidth: 0 }}>
                  <Box
                    component="button"
                    type="button"
                    title={i.path ?? undefined}
                    onClick={() => open(i, false)}
                    sx={{ display: "block", maxWidth: "100%", p: 0, border: 0, bgcolor: "transparent", color: "var(--oh-label)", font: "inherit", fontSize: 12.5, fontWeight: 600, textAlign: "left", cursor: "pointer", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", "&:hover": { color: "var(--oh-accent)" } }}
                  >
                    {i.name}
                  </Box>
                  <Typography noWrap sx={{ fontSize: 11.5, color: "var(--oh-label-3)" }}>
                    {i.chatTitle && (
                      <Box component="a" href="#" onClick={(e: React.MouseEvent) => { e.preventDefault(); if (i.chatId) onOpenChat(i.chatId); }} sx={{ color: "inherit", textDecoration: "none", "&:hover": { color: "var(--oh-accent)" } }}>
                        {i.chatTitle}
                      </Box>
                    )}
                    {i.when && ` · ${formatWhen(i.when)}`}
                    {` · ${size(i.size)}`}
                    {i.edits > 1 && ` · ${i.edits} edits`}
                  </Typography>
                </Box>
                <Tooltip title="Show in Finder">
                  <IconButton size="small" aria-label={`Show ${i.name} in Finder`} onClick={() => open(i, true)}>
                    <FinderIcon sx={{ fontSize: 16 }} />
                  </IconButton>
                </Tooltip>
              </Box>
            );
          })}
        </Box>
      )}
      {made.length > SHOWN && (
        <Button size="small" sx={{ mt: 0.5 }} onClick={() => setAll((a) => !a)}>
          {all ? "Show Fewer" : `Show All ${made.length}`}
        </Button>
      )}
      {sources.length > 0 && (
        <Typography sx={{ mt: 1, fontSize: 11.5, color: "var(--oh-label-3)", lineHeight: 1.45 }}>
          Also searchable: {sources.length} wiki {sources.length === 1 ? "source" : "sources"} ({sources.slice(0, 3).map((s) => s.name).join(", ")}
          {sources.length > 3 ? ", …" : ""}).
        </Typography>
      )}
      {error && (
        <Typography role="alert" sx={{ mt: 0.5, fontSize: 12, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
