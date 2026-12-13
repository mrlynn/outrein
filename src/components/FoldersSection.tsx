import { useEffect, useState } from "react";
import { Box, Button, IconButton, Tooltip, Typography } from "@mui/material";
import CloseIcon from "@mui/icons-material/CloseRounded";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { api, type FolderView } from "../api";

interface Props {
  /** Fixed folders for the preview and tests. Skips the backend. */
  fixture?: FolderView[];
}

/**
 * Folders every chat may use besides its own. A chat can also allow a folder
 * for itself from the approval card or the folder chip.
 */
export function FoldersSection({ fixture }: Props) {
  const [folders, setFolders] = useState<FolderView[]>(fixture ?? []);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture) return;
    api.listFolders(null).then(setFolders).catch(() => {});
  }, [fixture]);

  const add = async () => {
    setError(null);
    if (fixture) return;
    const picked = await openDialog({ directory: true, multiple: false, title: "Allow every chat to use a folder" });
    if (typeof picked !== "string") return;
    try {
      setFolders(await api.allowFolder(null, picked));
    } catch (e) {
      setError(String(e));
    }
  };

  const remove = async (f: FolderView) => {
    setError(null);
    if (fixture) {
      setFolders((all) => all.filter((x) => x.path !== f.path));
      return;
    }
    try {
      setFolders(await api.removeFolder(null, f.path));
    } catch (e) {
      setError(String(e));
    }
  };

  return (
    <Box sx={{ mt: 3 }}>
      <Typography variant="subtitle2">Folders outside the chat</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5 }}>
        Each chat works in its own folder. When a tool needs another one, the chat asks: allow once, for this chat, or
        always. Folders you always allow are listed here. Your home folder itself, system folders, ~/Library, ~/.ssh and
        other credential or shell startup files can never be allowed. The sandbox limits only what shell commands write:
        they can still read anywhere, and with the sandbox off they can do anything you can.
      </Typography>
      {folders.length === 0 ? (
        <Typography variant="body2" sx={{ color: "var(--oh-label-3)", mb: 1 }}>
          No folders are allowed in every chat.
        </Typography>
      ) : (
        <Box
          component="ul"
          sx={{ listStyle: "none", m: 0, mb: 1, p: 0, borderRadius: "8px", boxShadow: "inset 0 0 0 0.5px var(--oh-separator)" }}
        >
          {folders.map((f) => (
            <Box
              component="li"
              key={f.path}
              sx={{ display: "flex", alignItems: "center", gap: 1, px: 1.25, py: 0.5, "& + &": { borderTop: "0.5px solid var(--oh-separator)" } }}
            >
              <Tooltip title={f.path}>
                <Typography sx={{ flex: 1, fontFamily: "var(--oh-mono)", fontSize: 12 }}>{f.display}</Typography>
              </Tooltip>
              {!f.exists && (
                <Typography variant="caption" sx={{ color: "var(--oh-label-3)" }}>
                  not created yet
                </Typography>
              )}
              <IconButton size="small" aria-label={`Stop allowing ${f.display}`} onClick={() => void remove(f)}>
                <CloseIcon sx={{ fontSize: 14 }} />
              </IconButton>
            </Box>
          ))}
        </Box>
      )}
      <Button variant="outlined" size="small" onClick={() => void add()}>
        Add Folder…
      </Button>
      {error && (
        <Typography variant="body2" color="error" sx={{ mt: 1 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
