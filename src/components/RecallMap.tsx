import { useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import CheckIcon from "@mui/icons-material/CheckRounded";
import CloseIcon from "@mui/icons-material/CloseRounded";
import { api, modelName, type ModelEntry, type RecallCell, type RecallRun } from "../api";
import { firstAtHome } from "../ui/place";

export const RECALL_SIZES = [1024, 2048, 4096];
export const RECALL_DEPTHS = [0.1, 0.3, 0.5, 0.7, 0.9];

const SLOW =
  "Each cell sends a prompt long enough to fill that context size, then asks for one planted fact. A laptop runs those prompts one at a time, so a full map takes a while. You can cancel and keep the cells that finished.";

interface Props {
  models: ModelEntry[];
  fixture?: RecallRun | null;
}

export function RecallMap({ models, fixture = null }: Props) {
  const [model, setModel] = useState(firstAtHome(models));
  const [run, setRun] = useState<RecallRun | null>(fixture);
  const [progress, setProgress] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture) {
      setRun(fixture);
      return;
    }
    api.latestRecallMap().then(setRun).catch(() => {});
  }, [fixture]);

  useEffect(() => {
    if (model) return;
    setModel(firstAtHome(models));
  }, [model, models]);

  async function start() {
    if (!model || busy) return;
    setBusy(true);
    setError(null);
    setProgress("Starting…");
    try {
      const finished = await api.runRecallMap(model, (event) => {
        if (event.event === "progress") {
          const depth = Math.round(event.data.depth * 100);
          setProgress(`Cell ${event.data.index + 1} of ${event.data.total} · ${event.data.size.toLocaleString()} tokens · ${depth}% depth`);
        } else if (event.event === "cell") {
          setRun((current) => mergeCell(current, model, event.data.cell));
        } else if (event.event === "finished") {
          setRun(event.data.run);
          setProgress(null);
        } else if (event.event === "started") {
          setRun({
            id: "live",
            model: event.data.model,
            fact: event.data.fact,
            createdAt: "",
            cancelled: false,
            cells: [],
          });
        }
      });
      setRun(finished);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
      setProgress(null);
    }
  }

  const shown = fixture ?? run;
  const recalled = shown?.cells.filter((cell) => cell.recalled).length ?? 0;
  const total = shown?.cells.length ?? 0;

  return (
    <Box>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.5, maxWidth: 680 }}>
        Plants one archive code at 10, 30, 50, 70, and 90 percent of the way through prompts of 1k, 2k, and 4k tokens, then asks the model to repeat the code. Green means it recalled the fact. {SLOW}
      </Typography>
      {!fixture && (
        <Box sx={{ display: "flex", alignItems: "center", gap: 1.25, mt: 1.5, flexWrap: "wrap" }}>
          <Box
            component="select"
            aria-label="Model"
            value={model}
            disabled={busy}
            onChange={(event) => setModel(event.target.value)}
            sx={{
              font: "inherit",
              fontSize: 15,
              borderRadius: "8px",
              border: "0.5px solid var(--oh-separator)",
              bgcolor: "var(--oh-fill)",
              color: "var(--oh-label)",
              px: 1,
              py: 0.6,
            }}
          >
            {models.map((entry) => (
              <option key={entry.key} value={entry.key}>
                {entry.name}
              </option>
            ))}
          </Box>
          <Button variant="contained" disabled={busy || !model} onClick={start}>
            {busy ? "Running…" : "Run recall map"}
          </Button>
          {busy && (
            <Button variant="text" onClick={() => api.cancelRecallMap().catch(() => {})}>
              Cancel
            </Button>
          )}
          {progress && (
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }} role="status">
              {progress}
            </Typography>
          )}
        </Box>
      )}
      {error && (
        <Typography sx={{ fontSize: 15, color: "var(--oh-orange)", mt: 1 }}>{error}</Typography>
      )}
      {shown && (
        <Box sx={{ mt: 2 }}>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 1 }}>
            {modelName(shown.model) || shown.model}
            {shown.fact ? ` · ${shown.fact}` : ""}
            {total > 0 ? ` · ${recalled} of ${total} recalled` : ""}
            {shown.cancelled ? " · cancelled" : ""}
          </Typography>
          <RecallGrid cells={shown.cells} />
        </Box>
      )}
    </Box>
  );
}

function mergeCell(current: RecallRun | null, model: string, cell: RecallCell): RecallRun {
  const base: RecallRun = current ?? {
    id: "live",
    model,
    fact: "",
    createdAt: "",
    cancelled: false,
    cells: [],
  };
  const cells = base.cells.filter((item) => !(item.size === cell.size && item.depth === cell.depth));
  cells.push(cell);
  return { ...base, cells };
}

export function RecallGrid({ cells }: { cells: RecallCell[] }) {
  return (
    <Box
      role="grid"
      aria-label="Recall map"
      sx={{ display: "grid", gridTemplateColumns: `88px repeat(${RECALL_DEPTHS.length}, minmax(72px, 1fr))`, gap: 0.6, maxWidth: 720 }}
    >
      <Box />
      {RECALL_DEPTHS.map((depth) => (
        <Typography key={depth} sx={{ fontSize: 12, color: "var(--oh-label-2)", textAlign: "center" }}>
          {Math.round(depth * 100)}%
        </Typography>
      ))}
      {RECALL_SIZES.map((size) => (
        <Box key={size} sx={{ display: "contents" }}>
          <Typography sx={{ fontSize: 13, fontWeight: 600, alignSelf: "center" }}>{size.toLocaleString()}</Typography>
          {RECALL_DEPTHS.map((depth) => {
            const cell = cells.find((item) => item.size === size && Math.abs(item.depth - depth) < 0.001);
            return <RecallCellView key={`${size}-${depth}`} cell={cell} />;
          })}
        </Box>
      ))}
    </Box>
  );
}

function RecallCellView({ cell }: { cell: RecallCell | undefined }) {
  if (!cell) {
    return (
      <Box className="oh-recall-cell oh-recall-empty" role="gridcell" aria-label="Not run">
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)" }}>—</Typography>
      </Box>
    );
  }
  const word = cell.recalled ? "Yes" : "No";
  return (
    <Box
      className={`oh-recall-cell ${cell.recalled ? "oh-recall-yes" : "oh-recall-no"}`}
      role="gridcell"
      aria-label={`${cell.size} tokens at ${Math.round(cell.depth * 100)} percent, ${word}`}
      title={cell.output || cell.error || word}
    >
      {cell.recalled ? <CheckIcon sx={{ fontSize: 18 }} aria-hidden /> : <CloseIcon sx={{ fontSize: 18 }} aria-hidden />}
      <Typography component="span" sx={{ fontSize: 13, fontWeight: 700 }}>
        {word}
      </Typography>
    </Box>
  );
}
