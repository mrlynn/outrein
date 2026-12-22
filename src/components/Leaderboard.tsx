import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Box, Typography } from "@mui/material";
import { formatBytes, modelName, type BoardRow } from "../api";
import { filterBoard, formatScore, formatTps, formatTtft, sortBoard, type BoardSortKey, type SortDir } from "../board/logic";
import { formatWhen } from "../ui/format";
import { EmptyState } from "./design";

const COLUMNS: { key: BoardSortKey; label: string }[] = [
  { key: "model", label: "Model" },
  { key: "quant", label: "Quant" },
  { key: "tokensPerSecond", label: "Tokens per second" },
  { key: "ttftMs", label: "Time to first token" },
  { key: "memoryBytes", label: "Memory" },
  { key: "probeScore", label: "Probe score" },
  { key: "whPerPassed", label: "Wh per passed probe" },
  { key: "lastRun", label: "Last run" },
];

export function Leaderboard({ rows, revealEnergy = 0 }: { rows: BoardRow[]; revealEnergy?: number }) {
  const [key, setKey] = useState<BoardSortKey>("probeScore");
  const [dir, setDir] = useState<SortDir>("desc");
  const [fitsAbove, setFitsAbove] = useState(false);
  const [minimum, setMinimum] = useState(80);
  const [explain, setExplain] = useState(false);
  const [showEnergy, setShowEnergy] = useState(true);

  useEffect(() => {
    if (revealEnergy > 0) setShowEnergy(true);
  }, [revealEnergy]);

  const columns = showEnergy ? COLUMNS : COLUMNS.filter((column) => column.key !== "whPerPassed");

  const shown = useMemo(() => {
    const filtered = filterBoard(rows, fitsAbove, fitsAbove ? minimum / 100 : null);
    return sortBoard(filtered, key, dir);
  }, [rows, fitsAbove, minimum, key, dir]);

  const sortBy = (next: BoardSortKey) => {
    if (next === key) {
      setDir((current) => (current === "asc" ? "desc" : "asc"));
      return;
    }
    setKey(next);
    setDir(next === "model" || next === "quant" ? "asc" : "desc");
  };

  return (
    <Box>
      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1.5, mb: 1 }}>
        <Typography component="h2" sx={{ fontSize: 19, fontWeight: 650, flex: 1 }}>
          This machine
        </Typography>
        <Box
          component="button"
          type="button"
          aria-expanded={explain}
          onClick={() => setExplain((on) => !on)}
          sx={{ border: 0, bgcolor: "transparent", color: "var(--oh-accent)", font: "inherit", fontSize: 15, fontWeight: 600, cursor: "pointer" }}
        >
          How to read this
        </Box>
      </Box>
      {explain && (
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 1.5, maxWidth: 680, lineHeight: 1.5 }}>
          These rows are your own probe and lab runs on this computer. Nothing is uploaded. Tokens per second is the average decode rate. Time to first token adds the model load time and the prompt evaluation time Ollama reported. Memory is the VRAM from the last time that model was loaded. A row fits when that memory is within this machine’s budget. Probe score is the average of the scores those runs recorded. Watt-hours per passed probe divide the estimated energy by the passes that had a duration. A pass with no timing leaves the cell unknown, so the number is not quietly low. An older run that did not store these facts shows unknown.
        </Typography>
      )}
      <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, mb: 1.5, flexWrap: "wrap" }}>
        <Box component="label" sx={{ display: "inline-flex", alignItems: "center", gap: 0.75, fontSize: 15 }}>
          <input
            type="checkbox"
            checked={fitsAbove}
            onChange={(event) => setFitsAbove(event.target.checked)}
          />
          Fits and scores above
        </Box>
        <Box
          component="input"
          aria-label="Minimum probe score"
          type="number"
          min={0}
          max={100}
          value={minimum}
          disabled={!fitsAbove}
          onChange={(event) => setMinimum(Number(event.target.value))}
          sx={{
            width: 72,
            font: "inherit",
            fontSize: 15,
            px: 1,
            py: 0.4,
            borderRadius: "var(--oh-radius-xs)",
            border: "0.5px solid var(--oh-separator)",
            bgcolor: "var(--oh-content)",
            color: "inherit",
          }}
        />
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>%</Typography>
        <Box component="label" sx={{ display: "inline-flex", alignItems: "center", gap: 0.75, fontSize: 15 }}>
          <input type="checkbox" checked={showEnergy} onChange={(event) => setShowEnergy(event.target.checked)} />
          Wh per passed probe
        </Box>
      </Box>
      {rows.length === 0 ? (
        <EmptyState title="No runs on this machine yet" body="Scores and speed show up here after a probe or a lab experiment." />
      ) : (
        <Box sx={{ overflowX: "auto" }}>
          <Box component="table" sx={{ width: "100%", borderCollapse: "collapse", fontSize: 15 }}>
            <Box component="thead">
              <Box component="tr">
                {columns.map((column) => {
                  const active = column.key === key;
                  const ariaSort = active ? (dir === "asc" ? "ascending" : "descending") : "none";
                  return (
                    <Box component="th" key={column.key} scope="col" aria-sort={ariaSort} sx={{ textAlign: "left", fontWeight: 600, py: 0.75, pr: 1.5, borderBottom: "0.5px solid var(--oh-separator)", whiteSpace: "nowrap" }}>
                      <Box
                        component="button"
                        type="button"
                        onClick={() => sortBy(column.key)}
                        sx={{ border: 0, bgcolor: "transparent", font: "inherit", fontWeight: 650, color: "inherit", cursor: "pointer", p: 0 }}
                      >
                        {column.label}
                        {active ? (dir === "asc" ? " ↑" : " ↓") : ""}
                      </Box>
                    </Box>
                  );
                })}
              </Box>
            </Box>
            <Box component="tbody">
              {shown.length === 0 && (
                <Box component="tr">
                  <Box component="td" colSpan={columns.length} sx={{ py: 1.5, color: "var(--oh-label-2)" }}>
                    Nothing on this machine fits and scores that high.
                  </Box>
                </Box>
              )}
              {shown.map((row) => (
                <Box component="tr" key={`${row.model}-${row.quant}`}>
                  <Cell>{modelName(row.model)}</Cell>
                  <Cell>{row.quant || "unknown"}</Cell>
                  <Cell>{formatTps(row.tokensPerSecond)}</Cell>
                  <Cell>{formatTtft(row.ttftMs)}</Cell>
                  <Cell>
                    {row.memoryBytes != null ? formatBytes(row.memoryBytes) : "unknown"}
                    <Box component="span" sx={{ display: "block", fontSize: 12, color: "var(--oh-label-2)" }}>
                      {row.memoryBytes == null ? "Not recorded" : row.fits ? "Fits" : "Over this machine"}
                    </Box>
                  </Cell>
                  <Cell>{formatScore(row.probeScore)}</Cell>
                  {showEnergy && (
                    <Cell>
                      {row.whLabel}
                      <Box component="span" sx={{ display: "block", fontSize: 12, color: "var(--oh-label-2)" }}>
                        {row.energySource === "measured" ? "Measured power" : "Estimate"}
                      </Box>
                    </Cell>
                  )}
                  <Cell>
                    <Box component="span" sx={{ whiteSpace: "nowrap" }}>
                      {formatWhen(row.lastRun)}
                    </Box>
                  </Cell>
                </Box>
              ))}
            </Box>
          </Box>
        </Box>
      )}
    </Box>
  );
}

function Cell({ children }: { children: ReactNode }) {
  return (
    <Box component="td" sx={{ py: 0.85, pr: 1.5, borderBottom: "0.5px solid var(--oh-separator)", verticalAlign: "top", fontVariantNumeric: "tabular-nums" }}>
      {children}
    </Box>
  );
}
