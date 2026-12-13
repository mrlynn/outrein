import { useEffect, useState } from "react";
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  Stack,
  Switch,
  TextField,
  Typography,
} from "@mui/material";
import FlagIcon from "@mui/icons-material/FlagRounded";
import { api, type GoalSpec, type GoalSuggestions } from "../api";

interface Props {
  open: boolean;
  /** The chat's folder. Goal mode needs one. */
  workspace: string | null;
  initialObjective: string;
  modelLabel: string;
  onClose: () => void;
  onStart: (spec: GoalSpec) => void;
  onChooseWorkspace: () => void;
  /** Suggestions to show without asking the app, for previews and tests. */
  suggestionsFixture?: GoalSuggestions;
}

const DEFAULTS = { maxTurns: 20, maxMinutes: 60, stuckTurns: 3, checkTimeoutSecs: 20 * 60 };

const basename = (p: string) => p.split("/").filter(Boolean).pop() ?? p;

/** Sets up a goal: what to achieve, the command that proves it, and the budget. */
export function GoalDialog({
  open,
  workspace,
  initialObjective,
  modelLabel,
  onClose,
  onStart,
  onChooseWorkspace,
  suggestionsFixture,
}: Props) {
  const [objective, setObjective] = useState(initialObjective);
  const [check, setCheck] = useState("");
  const [setup, setSetup] = useState("");
  const [turns, setTurns] = useState(String(DEFAULTS.maxTurns));
  const [minutes, setMinutes] = useState(String(DEFAULTS.maxMinutes));
  const [tokens, setTokens] = useState("");
  const [planFirst, setPlanFirst] = useState(true);
  const [worktree, setWorktree] = useState(true);
  const [allowAsk, setAllowAsk] = useState(false);
  const [hints, setHints] = useState<GoalSuggestions | null>(null);

  useEffect(() => {
    if (!open) return;
    setObjective(initialObjective);
  }, [open, initialObjective]);

  useEffect(() => {
    if (!open || !workspace) {
      setHints(null);
      return;
    }
    let live = true;
    (suggestionsFixture ? Promise.resolve(suggestionsFixture) : api.goalSuggestions(workspace))
      .then((h) => {
        if (!live) return;
        setHints(h);
        setCheck((c) => c || h.checks[0] || "");
        setSetup((s) => s || h.setup || "");
      })
      .catch(() => live && setHints(null));
    return () => {
      live = false;
    };
  }, [open, workspace, suggestionsFixture]);

  const isRepo = hints?.isRepo ?? false;
  const turnsN = Number(turns);
  const minutesN = Number(minutes);
  const tokensN = tokens.trim() ? Number(tokens) : null;
  const valid =
    !!workspace &&
    !!objective.trim() &&
    !!check.trim() &&
    Number.isInteger(turnsN) &&
    turnsN >= 1 &&
    turnsN <= 200 &&
    Number.isInteger(minutesN) &&
    minutesN >= 1 &&
    minutesN <= 1440 &&
    (tokensN === null || (Number.isInteger(tokensN) && tokensN > 0));

  const start = () => {
    if (!valid) return;
    onStart({
      objective: objective.trim(),
      checkCommand: check.trim(),
      setupCommand: setup.trim() || null,
      maxTurns: turnsN,
      maxMinutes: minutesN,
      maxTokens: tokensN,
      stuckTurns: DEFAULTS.stuckTurns,
      checkTimeoutSecs: DEFAULTS.checkTimeoutSecs,
      planFirst,
      allowAsk,
      worktree: isRepo && worktree,
    });
  };

  return (
    <Dialog
      open={open}
      onClose={onClose}
      maxWidth="sm"
      fullWidth
      onKeyDown={(e) => {
        if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
          e.preventDefault();
          start();
        }
      }}
    >
      <DialogTitle sx={{ display: "flex", alignItems: "center", gap: 1, fontSize: 15 }}>
        <FlagIcon fontSize="small" sx={{ color: "var(--oh-accent)" }} />
        Start a goal
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mb: 2 }}>
          {modelLabel} keeps working, turn after turn, until the check command passes. Done means the check exits 0,
          not that the model says so.
        </Typography>
        {!workspace ? (
          <Box sx={{ p: 2, borderRadius: "8px", bgcolor: "var(--oh-fill)", mb: 1 }}>
            <Typography sx={{ fontSize: 13, mb: 1 }}>
              Goal mode works on a project folder, ideally a git repository, so the work lands on its own branch.
            </Typography>
            <Button size="small" variant="contained" onClick={onChooseWorkspace}>
              Choose Folder…
            </Button>
          </Box>
        ) : (
          <Stack spacing={2}>
            <TextField
              autoFocus
              label="Goal"
              multiline
              minRows={2}
              maxRows={6}
              value={objective}
              onChange={(e) => setObjective(e.target.value)}
              placeholder="Make the CSV importer accept quoted newlines"
              size="small"
            />
            <Box>
              <TextField
                label="Check command"
                fullWidth
                value={check}
                onChange={(e) => setCheck(e.target.value)}
                placeholder="cargo test"
                size="small"
                helperText="Runs after every turn in the goal's folder. Exit 0 means the goal is met."
                slotProps={{ htmlInput: { spellCheck: false, style: { fontFamily: "var(--oh-mono)", fontSize: 12.5 } } }}
              />
              {!!hints?.checks.length && (
                <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, mt: 0.75 }}>
                  {hints.checks.map((c) => (
                    <Chip
                      key={c}
                      label={c}
                      size="small"
                      variant={c === check ? "filled" : "outlined"}
                      onClick={() => setCheck(c)}
                      sx={{ fontFamily: "var(--oh-mono)", fontSize: 11 }}
                    />
                  ))}
                </Box>
              )}
            </Box>
            <TextField
              label="Setup command (optional)"
              fullWidth
              value={setup}
              onChange={(e) => setSetup(e.target.value)}
              placeholder="npm ci"
              size="small"
              helperText="Runs once before the first turn. A new worktree has no installed packages."
              slotProps={{ htmlInput: { spellCheck: false, style: { fontFamily: "var(--oh-mono)", fontSize: 12.5 } } }}
            />
            <Stack direction="row" spacing={1.5}>
              <TextField
                label="Turns"
                size="small"
                value={turns}
                onChange={(e) => setTurns(e.target.value)}
                slotProps={{ htmlInput: { inputMode: "numeric" } }}
              />
              <TextField
                label="Minutes"
                size="small"
                value={minutes}
                onChange={(e) => setMinutes(e.target.value)}
                slotProps={{ htmlInput: { inputMode: "numeric" } }}
              />
              <TextField
                label="Token limit"
                size="small"
                value={tokens}
                placeholder="None"
                onChange={(e) => setTokens(e.target.value)}
                slotProps={{ htmlInput: { inputMode: "numeric" } }}
              />
            </Stack>
            <Box>
              <FormControlLabel
                control={<Switch size="small" checked={isRepo && worktree} disabled={!isRepo} onChange={(e) => setWorktree(e.target.checked)} />}
                label={
                  <Typography sx={{ fontSize: 13 }}>
                    {isRepo
                      ? `Work on a new branch off ${hints?.branch ?? "HEAD"}, in its own worktree`
                      : `${basename(workspace)} is not a git repository, so the goal works in place`}
                  </Typography>
                }
              />
              <FormControlLabel
                control={<Switch size="small" checked={planFirst} onChange={(e) => setPlanFirst(e.target.checked)} />}
                label={<Typography sx={{ fontSize: 13 }}>Plan first, and approve the plan once</Typography>}
              />
              <FormControlLabel
                control={<Switch size="small" checked={allowAsk} onChange={(e) => setAllowAsk(e.target.checked)} />}
                label={<Typography sx={{ fontSize: 13 }}>Run other tools set to Ask without asking</Typography>}
              />
            </Box>
            <Typography sx={{ fontSize: 11.5, color: "var(--oh-label-2)" }}>
              Pushes, branch switches, merges, <code>rm -rf</code> and <code>sudo</code> are blocked. File edits, cargo,
              npm and <code>git commit</code> run without asking. Your own command rules and hooks still apply. The goal
              stops when the check passes, the budget runs out, or {DEFAULTS.stuckTurns} turns in a row make no progress.
            </Typography>
          </Stack>
        )}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose}>Cancel</Button>
        <Button variant="contained" disabled={!valid} onClick={start}>
          Start Goal
        </Button>
      </DialogActions>
    </Dialog>
  );
}
