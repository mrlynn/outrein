import { useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import ArchiveIcon from "@mui/icons-material/ArchiveOutlined";
import TrashIcon from "@mui/icons-material/DeleteOutlined";
import { api, type MailMove } from "../api";

/** Under an answer: emails it archived or put in the trash, with Undo. */
export function MovedMail({ id }: { id: string }) {
  const [move, setMove] = useState<MailMove | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let here = true;
    api.mailMove(id).then(
      (m) => here && setMove(m),
      () => {},
    );
    return () => {
      here = false;
    };
  }, [id]);

  if (!move) return null;
  const emails = move.emails === 1 ? "1 email" : `${move.emails.toLocaleString()} emails`;
  const undo = async () => {
    setBusy(true);
    setError(null);
    try {
      setMove(await api.undoMailMove(id));
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  const Icon = move.trash ? TrashIcon : ArchiveIcon;
  return (
    <Box
      role="group"
      aria-label="Moved emails"
      sx={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 1.25, maxWidth: 680, mb: 2.5, px: 2, py: 1.25, borderRadius: "12px", bgcolor: "var(--oh-content)", boxShadow: "inset 0 0 0 0.5px var(--oh-separator)" }}
    >
      <Icon sx={{ fontSize: 20, color: "var(--oh-label-2)" }} />
      <Typography role="status" sx={{ flex: 1, minWidth: 0, fontSize: 15 }}>
        {move.back ? `${emails} back in your inbox` : `${emails} ${move.trash ? "in the trash" : "archived"}`}
      </Typography>
      {!move.back && (
        <Button onClick={undo} disabled={busy}>
          {busy ? "Undoing…" : "Undo"}
        </Button>
      )}
      {error && (
        <Typography role="alert" sx={{ flexBasis: "100%", fontSize: 14, color: "var(--oh-red)" }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
