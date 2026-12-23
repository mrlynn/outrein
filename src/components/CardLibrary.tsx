import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import type { CardSummary, Comparison, ExperimentCard } from "../api";
import { formatWhen } from "../ui/format";
import { CardView } from "./CardView";
import { EmptyState } from "./design";

function kindLabel(kind: CardSummary["kind"]): string {
  switch (kind) {
    case "probe":
      return "Probe";
    case "bakeoff":
      return "Bake-off";
    case "lab":
      return "Lab";
    case "prove":
      return "Before and after";
    default: {
      const unexpected: never = kind;
      return unexpected;
    }
  }
}

export function CardLibrary({
  cards,
  open,
  comparison,
  busy,
  error,
  onOpen,
  onClose,
  onImport,
  onExportJson,
  onExportPng,
  onRerun,
  onDelete,
}: {
  cards: CardSummary[];
  open?: ExperimentCard | null;
  comparison?: Comparison | null;
  busy?: boolean;
  error?: string | null;
  onOpen: (id: string) => void;
  onClose: () => void;
  onImport: (json: string) => void;
  onExportJson?: () => void;
  onExportPng?: () => void;
  onRerun?: () => void;
  onDelete?: (id: string) => void;
}) {
  const [importing, setImporting] = useState(false);
  const [json, setJson] = useState("");
  return (
    <Box>
      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1.5, mb: 1.5 }}>
        <Typography component="h2" sx={{ fontSize: 19, fontWeight: 650, flex: 1 }}>
          Cards
        </Typography>
        <Button variant="text" onClick={() => setImporting((on) => !on)} aria-expanded={importing}>
          Open card
        </Button>
      </Box>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, maxWidth: 640, lineHeight: 1.45 }}>
        A card is one result you can hand to someone else: the question, the dials, the verdict, and the facts needed to run it again. A re-run on this machine is compared as similar or different. The same numbers are not identical.
      </Typography>
      {importing && (
        <Box sx={{ mb: 2, display: "flex", flexDirection: "column", gap: 1, maxWidth: 640 }}>
          <Box
            component="textarea"
            aria-label="Card JSON"
            value={json}
            onChange={(event) => setJson(event.target.value)}
            placeholder="Paste a card’s JSON"
            sx={{
              minHeight: 96,
              font: "inherit",
              fontSize: 15,
              p: 1.25,
              borderRadius: "var(--oh-radius-sm)",
              border: "0.5px solid var(--oh-separator)",
              bgcolor: "var(--oh-content)",
              color: "inherit",
              resize: "vertical",
            }}
          />
          <Box sx={{ display: "flex", gap: 1 }}>
            <Button
              variant="contained"
              disabled={!json.trim()}
              onClick={() => {
                onImport(json);
                setJson("");
                setImporting(false);
              }}
            >
              Import
            </Button>
            <Button variant="text" onClick={() => setImporting(false)}>
              Cancel
            </Button>
          </Box>
        </Box>
      )}
      {error && (
        <Typography role="alert" sx={{ fontSize: 15, color: "var(--oh-red)", mb: 1.5 }}>
          {error}
        </Typography>
      )}
      {open ? (
        <Box>
          <Button variant="text" onClick={onClose} sx={{ mb: 1 }}>
            All cards
          </Button>
          <CardView
            card={open}
            comparison={comparison}
            busy={busy}
            error={null}
            onExportJson={onExportJson}
            onExportPng={onExportPng}
            onRerun={onRerun}
          />
        </Box>
      ) : cards.length === 0 ? (
        <EmptyState title="No cards yet" body="Save one from a probe scorecard, a bake-off, or a lab result." />
      ) : (
        <Box component="ul" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 1 }}>
          {cards.map((card) => (
            <Box component="li" key={card.id}>
              <Box
                component="button"
                type="button"
                onClick={() => onOpen(card.id)}
                sx={{
                  display: "block",
                  width: "100%",
                  textAlign: "left",
                  border: 0,
                  cursor: "pointer",
                  font: "inherit",
                  color: "inherit",
                  bgcolor: "var(--oh-elevated)",
                  boxShadow: "var(--oh-shadow-card)",
                  borderRadius: "var(--oh-radius-md)",
                  px: 2,
                  py: 1.5,
                }}
              >
                <Typography sx={{ fontSize: 13, fontWeight: 650, color: "var(--oh-accent)" }}>{kindLabel(card.kind)}</Typography>
                <Typography sx={{ fontSize: 18, fontWeight: 650, mt: 0.25 }}>{card.title}</Typography>
                <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mt: 0.35 }}>{card.question}</Typography>
                <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.75 }}>
                  {card.verdict} · {formatWhen(card.createdAt)}
                </Typography>
              </Box>
              {onDelete && (
                <Button variant="text" onClick={() => onDelete(card.id)} sx={{ mt: 0.25 }}>
                  Remove {card.title}
                </Button>
              )}
            </Box>
          ))}
        </Box>
      )}
    </Box>
  );
}
