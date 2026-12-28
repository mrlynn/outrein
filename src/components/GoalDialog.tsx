import { useEffect, useState } from "react";
import {
  Box,
  Button,
  Checkbox,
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
import FolderIcon from "@mui/icons-material/FolderRounded";
import { api, type GoalFolderChoices, type GoalSpec, type GoalSuggestions } from "../api";

interface Props {
  open: boolean;
  /** The chat's folder. Goal mode needs one. */
  workspace: string | null;
  /** The chat, for the other folders it may use. */
  conversationId?: string | null;
  initialObjective: string;
  modelLabel: string;
  onClose: () => void;
  onStart: (spec: GoalSpec) => void;
  onChooseWorkspace: () => void;
  /** Suggestions to show without asking the app, for previews and tests. */
  suggestionsFixture?: GoalSuggestions | ((folder: string) => GoalSuggestions);
  /** The folders to choose from, without asking the app, for previews and tests. */
  choicesFixture?: GoalFolderChoices;
  /** Points the chat's project at the goal's folder. */
  onProjectFolder?: (projectId: string, folder: string) => void;
}

/** `~/code/x` for a folder in a home folder, the path otherwise. */
export function tildePath(p: string): string {
  const m = p.match(/^\/Users\/[^/]+(\/.*)?$/) ?? p.match(/^\/home\/[^/]+(\/.*)?$/);
  return m ? `~${m[1] ?? ""}` : p;
}

const DEFAULTS = { maxTurns: 20, maxMinutes: 60, stuckTurns: 3, checkTimeoutSecs: 20 * 60 };

const basename = (p: string) => p.split("/").filter(Boolean).pop() ?? p;

const SOURCE_LABEL: Record<"chat" | "project" | "allowed", string> = {
  chat: "This chat's folder",
  project: "The project's folder",
  allowed: "A folder this chat may use",
};

/** One line under the folder chips: why this folder, and what happens to the chat. */
function folderNote(choices: GoalFolderChoices | null, folder: string | null, workspace: string | null): string {
  const pick = choices?.choices.find((c) => c.path === folder);
  const parts: string[] = [];
  if (choices?.leftWorktree && pick?.source === "chat") {
    parts.push(`This chat was still in an earlier goal's worktree, so the goal starts from ${tildePath(pick.path)} again.`);
  } else if (pick?.recommended && pick.reason && pick.source !== "chat") {
    parts.push(`Recommended: ${pick.reason.replace(/`/g, "")}`);
  }
  if (folder && folder !== workspace && !(choices?.leftWorktree && pick?.source === "chat")) {
    parts.push(`The chat moves to ${tildePath(folder)} for this goal.`);
  } else if (!parts.length) {
    parts.push("The goal works on this chat's folder. Pick another if the code lives elsewhere.");
  }
  return parts.join(" ");
}

/** A check that only builds or lints, which can't see most runtime errors. */
export function buildOnly(check: string): boolean {
  const parts = check.split(/&&|;/).map((p) => p.trim()).filter(Boolean);
  return (
    parts.length > 0 &&
    parts.every((p) => /^(npm run|pnpm( run)?|yarn( run)?|bun run|npx|next|tsc|eslint)\b.*\b(build|lint|typecheck|tsc|eslint)\b/.test(p) || /^(tsc|eslint)\b/.test(p))
  );
}

/** Sets up a goal: what to achieve, the command that proves it, and the budget. */
export function GoalDialog({
  open,
  workspace,
  conversationId,
  initialObjective,
  modelLabel,
  onClose,
  onStart,
  onChooseWorkspace,
  suggestionsFixture,
  choicesFixture,
  onProjectFolder,
}: Props) {
  const [objective, setObjective] = useState(initialObjective);
  const [check, setCheck] = useState("");
  const [setup, setSetup] = useState("");
  const [turns, setTurns] = useState(String(DEFAULTS.maxTurns));
  const [minutes, setMinutes] = useState(String(DEFAULTS.maxMinutes));
  const [tokens, setTokens] = useState("");
  const [planFirst, setPlanFirst] = useState(true);
  const [selfReview, setSelfReview] = useState(true);
  const [worktree, setWorktree] = useState(true);
  const [allowAsk, setAllowAsk] = useState(false);
  const [hints, setHints] = useState<GoalSuggestions | null>(null);
  // The folder the goal works on: the one the app recommends, which is the
  // chat's own unless the goal is plainly about another folder it may use.
  const [folder, setFolder] = useState<string | null>(workspace);
  const [choices, setChoices] = useState<GoalFolderChoices | null>(null);
  const [fixProject, setFixProject] = useState(false);

  useEffect(() => {
    if (!open) return;
    setObjective(initialObjective);
  }, [open, initialObjective]);

  useEffect(() => {
    if (!open) return;
    setFolder(workspace);
    setChoices(null);
    let live = true;
    const fallback: GoalFolderChoices = {
      choices: workspace ? [{ path: workspace, source: "chat", recommended: true }] : [],
    };
    (choicesFixture
      ? Promise.resolve(choicesFixture)
      : conversationId !== undefined
        ? api.goalFolders(conversationId ?? null, workspace, initialObjective)
        : Promise.resolve(fallback)
    )
      .then((c) => {
        if (!live) return;
        const list = c.choices.length ? c : fallback;
        setChoices(list);
        const pick = list.choices.find((x) => x.recommended) ?? list.choices[0];
        if (pick) setFolder(pick.path);
        // Offer to fix the project when the goal is plainly about another folder.
        setFixProject(!!(list.projectId && pick && pick.source !== "project" && pick.reason && pick.path !== list.projectFolder));
      })
      .catch(() => live && setChoices(fallback));
    return () => {
      live = false;
    };
    // The objective is read once, when the dialog opens; edits to it do not move the folder.
  }, [open, workspace, conversationId, choicesFixture]);

  useEffect(() => {
    // Never carry a check over from another folder or an earlier goal.
    setCheck("");
    setSetup("");
    setHints(null);
    if (!open || !folder) return;
    let live = true;
    const fixture = typeof suggestionsFixture === "function" ? suggestionsFixture(folder) : suggestionsFixture;
    (fixture ? Promise.resolve(fixture) : api.goalSuggestions(folder))
      .then((h) => {
        if (!live) return;
        setHints(h);
        setCheck(h.checks[0] ?? "");
        // Working in place on a folder with its packages installed needs no setup.
        setSetup(!h.isRepo && h.installed ? "" : (h.setup ?? ""));
      })
      .catch(() => live && setHints(null));
    return () => {
      live = false;
    };
  }, [open, folder, suggestionsFixture]);

  const here = folder ?? workspace ?? "";
  const isRepo = hints?.isRepo ?? false;
  const turnsN = Number(turns);
  const minutesN = Number(minutes);
  const tokensN = tokens.trim() ? Number(tokens) : null;
  const valid =
    !!folder &&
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
    if (fixProject && choices?.projectId && folder && folder !== choices.projectFolder) {
      onProjectFolder?.(choices.projectId, folder);
    }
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
      selfReview: isRepo && worktree && selfReview,
      allowAsk,
      worktree: isRepo && worktree,
      folder: folder && folder !== workspace ? folder : null,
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
      <DialogTitle sx={{ display: "flex", alignItems: "center", gap: 1, fontSize: 17 }}>
        <FlagIcon fontSize="small" sx={{ color: "var(--oh-accent)" }} />
        Start a goal
      </DialogTitle>
      <DialogContent>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 2 }}>
          {modelLabel} keeps working, turn after turn, until the check command passes. Done means the check exits 0,
          not that the model says so.
        </Typography>
        {!workspace ? (
          <Box sx={{ p: 2, borderRadius: "8px", bgcolor: "var(--oh-fill)", mb: 1 }}>
            <Typography sx={{ fontSize: 15, mb: 1 }}>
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
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 0.75 }}>Folder</Typography>
              <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.5, alignItems: "center" }}>
                {(choices?.choices ?? (workspace ? [{ path: workspace, source: "chat" as const, recommended: true }] : [])).map((c) => (
                  <Chip
                    key={c.path}
                    icon={<FolderIcon sx={{ fontSize: 16 }} />}
                    label={tildePath(c.path)}
                    size="small"
                    variant={c.path === folder ? "filled" : "outlined"}
                    color={c.path === folder ? "primary" : "default"}
                    onClick={() => setFolder(c.path)}
                    aria-pressed={c.path === folder}
                    title={SOURCE_LABEL[c.source]}
                    sx={{ fontFamily: "var(--oh-mono)", fontSize: 12 }}
                  />
                ))}
                <Button size="small" onClick={onChooseWorkspace} sx={{ minWidth: 0, fontSize: 13 }}>
                  Other…
                </Button>
              </Box>
              <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)", mt: 0.5 }}>
                {folderNote(choices, folder, workspace)}
                {hints?.repoRoot ? ` It sits inside the repository ${tildePath(hints.repoRoot)}, so the branch is made there.` : ""}
              </Typography>
              {choices?.projectId && folder && folder !== choices.projectFolder && (
                <FormControlLabel
                  sx={{ mt: 0.25 }}
                  control={<Checkbox size="small" checked={fixProject} onChange={(e) => setFixProject(e.target.checked)} />}
                  label={
                    <Typography sx={{ fontSize: 14 }}>
                      Make {tildePath(folder)} the folder of the {choices.projectName} project
                      {choices.projectFolder ? ` (now ${tildePath(choices.projectFolder)})` : ""}
                    </Typography>
                  }
                />
              )}
            </Box>
            <Box>
              <TextField
                label="Check command"
                fullWidth
                value={check}
                onChange={(e) => setCheck(e.target.value)}
                placeholder="cargo test"
                size="small"
                helperText={
                  hints && !hints.checks.length
                    ? `No test or build script found in ${tildePath(here)}. Type a command that exits 0 once the goal is met.`
                    : buildOnly(check)
                      ? `A build or lint can pass with a runtime error still in the code. If it passes now, the goal stops at once. A test that reproduces the problem is a better check.`
                      : `Runs in ${tildePath(here)} after every turn. Exit 0 means the goal is met.`
                }
                slotProps={{ htmlInput: { spellCheck: false, style: { fontFamily: "var(--oh-mono)", fontSize: 13 } } }}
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
                      sx={{ fontFamily: "var(--oh-mono)", fontSize: 12 }}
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
              slotProps={{ htmlInput: { spellCheck: false, style: { fontFamily: "var(--oh-mono)", fontSize: 13 } } }}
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
                  <Typography sx={{ fontSize: 15 }}>
                    {isRepo
                      ? `Work on a new branch off ${hints?.branch ?? "HEAD"}, in its own worktree`
                      : `${basename(here)} is not a git repository, so the goal works in place`}
                  </Typography>
                }
              />
              <FormControlLabel
                control={<Switch size="small" checked={planFirst} onChange={(e) => setPlanFirst(e.target.checked)} />}
                label={<Typography sx={{ fontSize: 15 }}>Plan first, and approve the plan once</Typography>}
              />
              <FormControlLabel
                control={
                  <Switch
                    size="small"
                    checked={isRepo && worktree && selfReview}
                    disabled={!isRepo || !worktree}
                    onChange={(e) => setSelfReview(e.target.checked)}
                  />
                }
                label={<Typography sx={{ fontSize: 15 }}>Review its own change before it finishes</Typography>}
              />
              <FormControlLabel
                control={<Switch size="small" checked={allowAsk} onChange={(e) => setAllowAsk(e.target.checked)} />}
                label={<Typography sx={{ fontSize: 15 }}>Run other tools set to Ask without asking</Typography>}
              />
            </Box>
            <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-2)" }}>
              Pushes, branch switches, merges, <code>rm -rf</code> and <code>sudo</code> are blocked. File edits, cargo,
              npm and <code>git commit</code> run without asking. Your own command rules and hooks still apply. The goal
              stops when the check passes and its review is done, the budget runs out, or {DEFAULTS.stuckTurns} turns in a row make no progress.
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
