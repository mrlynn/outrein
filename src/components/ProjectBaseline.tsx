import { useEffect, useState } from "react";
import { Box, Button, CircularProgress, Collapse, Typography } from "@mui/material";
import CheckCircleIcon from "@mui/icons-material/CheckCircle";
import CancelIcon from "@mui/icons-material/Cancel";
import { api, type Charter, type CommandResult, type Measurement } from "../api";
import { CARD_SX, CARD_TITLE_SX } from "../ui/surfaces";
import { formatDuration, formatWhen } from "../ui/format";

interface Props {
  projectId: string;
  charter: Charter;
  /** A fixed measurement for the preview and tests; `null` = never measured. Actions then stay local. */
  fixture?: Measurement | null;
}

const clean = (e: unknown) => String(e).replace(/^Error: /, "");
const MONO = "var(--oh-mono, ui-monospace, SFMono-Regular, Menlo, monospace)";

/** "41" for a count, "1,204.5" for anything else. */
const number = (v: number) => v.toLocaleString(undefined, { maximumFractionDigits: 1 });

/**
 * Where your project stands: the charter's commands, run on main in a
 * separate copy of the repository. This is the baseline every change is
 * measured against, and what fails here is the first thing to fix.
 */
export function ProjectBaseline({ projectId, charter, fixture }: Props) {
  const local = fixture !== undefined;
  const [m, setM] = useState<Measurement | null>(fixture ?? null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);

  useEffect(() => {
    if (local) {
      setM(fixture ?? null);
      return;
    }
    let live = true;
    api
      .ratchetMeasurement(projectId)
      .then((got) => live && setM(got))
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [projectId, local, fixture]);

  const measure = async () => {
    setBusy(true);
    setError(null);
    try {
      if (!local) setM(await api.ratchetMeasure(projectId));
    } catch (e) {
      setError(clean(e));
    } finally {
      setBusy(false);
    }
  };

  // Rows in charter order; a command added since the last measurement shows as not yet run.
  const rows = charter.commands.map((c) => ({ c, r: m?.results.find((x) => x.id === c.id) ?? null }));
  const passed = rows.filter((x) => x.r?.passed).length;
  const setupFailed = m?.setup && !m.setup.passed;
  const primary = charter.metrics.find((x) => x.primary)?.id.replace(/^cmd:/, "");

  return (
    <Box component="section" aria-label="Where it stands" sx={CARD_SX}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 0.25 }}>
        <Typography component="h2" sx={{ ...CARD_TITLE_SX, flex: 1 }}>
          Where It Stands
        </Typography>
        <Button
          size="small"
          variant={m ? "text" : "contained"}
          disabled={busy || charter.commands.length === 0}
          onClick={() => void measure()}
          startIcon={busy ? <CircularProgress size={14} color="inherit" /> : undefined}
        >
          {busy ? "Measuring…" : m ? "Measure Again" : "Measure Now"}
        </Button>
      </Box>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45, mb: 1 }}>
        {busy
          ? "Running your commands on main in a separate copy of the project. Your working folder isn't touched."
          : m
            ? `${m.base} · ${m.sha.slice(0, 7)} · measured ${formatWhen(m.at)} in ${formatDuration(m.seconds * 1000)}. ${
                setupFailed ? "Setup failed, so nothing else ran." : `${passed} of ${rows.length} pass.`
              }`
            : "Measure Now runs these commands on main in a separate copy of the project, so you can see where it stands before anything changes. Every change is measured against this."}
      </Typography>

      {setupFailed && m?.setup && <Result c={{ name: "Setup", run: m.setup.run }} r={m.setup} open={open === "setup"} onToggle={() => setOpen(open === "setup" ? null : "setup")} />}
      <Box role="list" aria-label="Commands">
        {rows.map(({ c, r }) => (
          <Result key={c.id} c={c} r={r} primary={c.id === primary} open={open === c.id} onToggle={() => setOpen(open === c.id ? null : c.id)} />
        ))}
      </Box>

      {m && !busy && passed < rows.length && !setupFailed && (
        <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)", mt: 1 }}>
          Each failing command is now in the backlog. Approve it there, and a run fixes it on its own branch, one change at a time.
        </Typography>
      )}
      {error && (
        <Typography role="alert" sx={{ fontSize: 13, color: "var(--oh-red, #c0392b)", mt: 1 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}

function Result({
  c,
  r,
  primary = false,
  open,
  onToggle,
}: {
  c: { name: string; run: string; pattern?: string; hidden?: boolean };
  r: CommandResult | null;
  primary?: boolean;
  open: boolean;
  onToggle: () => void;
}) {
  const state = r ? (r.passed ? "passed" : r.timedOut ? "timed out" : "failed") : "not run yet";
  return (
    <Box role="listitem" sx={{ borderTop: "1px solid var(--oh-separator)", py: 0.75 }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
        <Box aria-label={state} sx={{ display: "flex", width: 18, justifyContent: "center", flexShrink: 0 }}>
          {r ? (
            r.passed ? (
              <CheckCircleIcon sx={{ fontSize: 17, color: "var(--oh-green, #2e8b57)" }} />
            ) : (
              <CancelIcon sx={{ fontSize: 17, color: "var(--oh-red, #c0392b)" }} />
            )
          ) : (
            <Box sx={{ width: 9, height: 9, borderRadius: "50%", border: "1.5px solid var(--oh-label-3)" }} />
          )}
        </Box>
        <Box sx={{ flex: 1, minWidth: 0 }}>
          <Typography sx={{ fontSize: 14.5, fontWeight: 600, lineHeight: 1.3 }}>
            {c.name}
            {primary && (
              <Box component="span" sx={{ ml: 0.75, fontSize: 13, fontWeight: 600, color: "var(--oh-accent)" }}>
                primary
              </Box>
            )}
            {c.hidden && (
              <Box component="span" sx={{ ml: 0.75, fontSize: 13, fontWeight: 500, color: "var(--oh-label-3)" }}>
                held out
              </Box>
            )}
          </Typography>
          <Typography sx={{ fontFamily: MONO, fontSize: 12, color: "var(--oh-label-2)", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{c.run}</Typography>
        </Box>
        {r?.value != null && (
          <Typography
            sx={{ fontSize: 15, fontWeight: 600, fontVariantNumeric: "tabular-nums" }}
            aria-label={`Reads ${number(r.value)}`}
            title={r.values && r.values.length > 1 ? `Middle of ${r.values.length} runs: ${r.values.map(number).join(", ")}` : undefined}
          >
            {number(r.value)}
          </Typography>
        )}
        {r && (
          <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)", width: 52, textAlign: "right", fontVariantNumeric: "tabular-nums" }}>
            {formatDuration(r.seconds * 1000)}
          </Typography>
        )}
        {r && r.tail && (
          <Button size="small" color="inherit" onClick={onToggle} sx={{ minWidth: 0, px: 1, color: "var(--oh-label-2)" }} aria-expanded={open}>
            {open ? "Hide" : r.passed ? "Output" : "Why"}
          </Button>
        )}
      </Box>
      {r && (
        <Collapse in={open} unmountOnExit>
          <Box
            component="pre"
            sx={{ fontFamily: MONO, fontSize: 11.5, lineHeight: 1.45, m: 0, mt: 0.75, ml: 3.25, p: 1, borderRadius: "8px", bgcolor: "var(--oh-fill)", maxHeight: 220, overflow: "auto", whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}
          >
            {r.timedOut ? `${r.tail}` : r.exit == null ? r.tail : `${r.tail}\n\nexit ${r.exit}`}
          </Box>
        </Collapse>
      )}
    </Box>
  );
}
