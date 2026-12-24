import { Box, Button, Typography } from "@mui/material";
import StarIcon from "@mui/icons-material/StarRounded";
import type { HubPage, HubRow } from "../api";
import { EmptyNote, formatCount } from "../components/learn";
import { ListRow } from "./controls";
import { CAPABILITIES, MemoryGauge, Monogram } from "./marks";
import { rowMeta, rowWarning } from "./hub";
import { publishedFor, totals } from "./kitScores";

/** Discover's list: GGUF repos, each with what it can do and how much of this Mac it takes. */
export function HubRows({
  page,
  rows,
  tooBig,
  fitsOnly,
  onShowAll,
  loading,
  selected,
  onSelect,
}: {
  page: HubPage | null;
  rows: HubRow[];
  /** Matches that need more memory than this Mac has. */
  tooBig: number;
  fitsOnly: boolean;
  onShowAll: () => void;
  loading: boolean;
  selected: string | null;
  onSelect: (row: HubRow) => void;
}) {
  if (!page) {
    return loading ? (
      <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
        {[0, 1, 2, 3, 4, 5].map((i) => (
          <Box key={i} className="oh-skeleton" sx={{ height: 56, borderRadius: "12px" }} />
        ))}
      </Box>
    ) : null;
  }
  const mac = page.budgetTypical ? "a typical 64 GB Mac" : "this Mac";
  return (
    <Box sx={{ opacity: loading ? 0.6 : 1, transition: "opacity 120ms" }} aria-busy={loading}>
      {rows.map((row) => (
        <Row key={row.id} row={row} budgetGb={page.budgetGb} selected={row.id === selected} onSelect={() => onSelect(row)} />
      ))}
      {rows.length === 0 && (
        <EmptyNote
          title={tooBig > 0 && fitsOnly ? "Nothing here fits" : "Nothing matched"}
          body={tooBig > 0 && fitsOnly ? `Every match needs more than the ${Math.round(page.budgetGb)} GB ${mac} has for models.` : "Try a family name, such as Qwen or Gemma, or clear a filter."}
        />
      )}
      {fitsOnly && tooBig > 0 && (
        <Box sx={{ px: 1.25, pt: 1.5 }}>
          <Button variant="text" onClick={onShowAll} sx={{ px: 0 }}>
            Show {tooBig} more too big for {mac}
          </Button>
        </Box>
      )}
      {rows.length > 0 && (
        <Typography sx={{ px: 1.25, pt: 1, fontSize: 13, lineHeight: 1.5, color: "var(--oh-label-2)" }}>
          GGUF models on Hugging Face. Sizes are for a 4-bit version, against the {Math.round(page.budgetGb)} GB {mac} has for models. A star marks a pick.
        </Typography>
      )}
    </Box>
  );
}

function Row({ row, budgetGb, selected, onSelect }: { row: HubRow; budgetGb: number; selected: boolean; onSelect: () => void }) {
  const warning = rowWarning(row);
  const run = publishedFor(row.repo);
  const score = run && totals(run);
  const can = CAPABILITIES.filter((c) => row.capabilities.includes(c.id));
  return (
    <ListRow
      selected={selected}
      onSelect={onSelect}
      label={[
        row.name,
        `by ${row.publisher}`,
        row.featured ? "a pick for this Mac" : null,
        row.installed ? "on this Mac" : null,
        row.tooBig ? "too big for this Mac" : null,
        warning,
        score ? `passed ${score.always} of ${score.jobs} real jobs` : null,
        ...can.map((c) => c.label),
      ]
        .filter(Boolean)
        .join(", ")}
    >
      <Monogram name={row.publisher} />
      <Box sx={{ flex: 1, minWidth: 0 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.5 }}>
          <Typography
            title={row.repo}
            sx={{
              fontSize: 15,
              fontWeight: 600,
              letterSpacing: "-0.005em",
              display: "-webkit-box",
              WebkitLineClamp: 2,
              WebkitBoxOrient: "vertical",
              overflow: "hidden",
            }}
          >
            {row.name}
          </Typography>
          {row.featured && <StarIcon titleAccess={row.vetting ?? undefined} sx={{ fontSize: 16, color: "var(--oh-accent)", flexShrink: 0 }} />}
        </Box>
        <Typography noWrap sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
          {rowMeta(row)}
        </Typography>
        {(can.length > 0 || warning || row.installed || row.downloads != null || score) && (
          <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mt: 0.35, fontSize: 12, color: "var(--oh-label-2)" }}>
            {can.map(({ id, label, Icon }) => (
              <Icon key={id} titleAccess={label} sx={{ fontSize: 15 }} />
            ))}
            {score && (
              <Box component="span" title="Jobs it passed every time, over five kinds of work" sx={{ fontWeight: 600, color: "var(--oh-label)", whiteSpace: "nowrap" }}>
                {score.always} of {score.jobs} jobs
              </Box>
            )}
            {row.downloads != null && <span>{formatCount(row.downloads)} downloads</span>}
            {row.installed && <Box component="span" sx={{ fontWeight: 600, color: "var(--oh-accent)" }}>On this Mac</Box>}
            {warning && <Box component="span" sx={{ color: "var(--oh-orange)", fontWeight: 600 }}>{warning}</Box>}
          </Box>
        )}
      </Box>
      <MemoryGauge bytes={row.estimateBytes} budgetGb={budgetGb} tooBig={row.tooBig} />
    </ListRow>
  );
}
