import { useEffect, useState } from "react";
import { Box, FormControlLabel, MenuItem, Select, Switch, TextField, Typography } from "@mui/material";
import { api, type GitPractices, type GitSettings } from "../api";

const DEFAULTS: GitSettings = {
  enabled: true,
  onMain: "ask",
  trailer: "Assisted-by: OpenHarness ({model})",
  remote: true,
};

interface Props {
  /** Fixed settings for the preview and tests. Skips loading from the backend. */
  fixture?: GitPractices;
}

/**
 * How the agent works with git, after Claude Code: status first, a branch of
 * its own, small credited commits, no force pushes, and pushes only on request.
 */
export function GitSection({ fixture }: Props) {
  const [settings, setSettings] = useState<GitSettings>(fixture?.settings ?? DEFAULTS);
  const [gh, setGh] = useState(fixture?.gh ?? false);
  const [trailer, setTrailer] = useState(settings.trailer);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture) return;
    api
      .getGitPractices()
      .then((p) => {
        setSettings(p.settings);
        setTrailer(p.settings.trailer);
        setGh(p.gh);
      })
      .catch(() => {});
  }, [fixture]);

  const change = async (patch: Partial<GitSettings>) => {
    const next = { ...settings, ...patch };
    setError(null);
    setSettings(next);
    if (fixture) return;
    try {
      setSettings(await api.saveGitPractices(next));
    } catch (err) {
      setError(String(err));
    }
  };

  return (
    <Box sx={{ mb: 2 }}>
      <FormControlLabel
        sx={{ alignItems: "flex-start", mb: 1 }}
        control={<Switch checked={settings.enabled} onChange={(e) => void change({ enabled: e.target.checked })} />}
        label={
          <Box>
            <Typography variant="body2">Work with git the careful way</Typography>
            <Typography variant="body2" color="text.secondary">
              In a git folder the agent sees the branch and uncommitted files each turn, follows a few short rules,
              and uses git tools instead of hand-typed commands. Commits get a tidy message and a credit line, and
              files that look like secrets are never committed. Force pushes, hard resets and other commands that
              throw work away always ask, even when shell commands are allowed.
            </Typography>
          </Box>
        }
      />
      <Box sx={{ display: "grid", gridTemplateColumns: "200px 1fr", gap: 1.5, alignItems: "center", opacity: settings.enabled ? 1 : 0.5 }}>
        <Typography variant="body2">On main or master</Typography>
        <Select
          size="small"
          value={settings.onMain}
          disabled={!settings.enabled}
          onChange={(e) => void change({ onMain: e.target.value as GitSettings["onMain"] })}
          inputProps={{ "aria-label": "On main or master" }}
          sx={{ maxWidth: 360 }}
        >
          <MenuItem value="ask">Ask once per chat (default)</MenuItem>
          <MenuItem value="branch">Make a branch without asking</MenuItem>
          <MenuItem value="stay">Stay on the branch</MenuItem>
        </Select>
        <Typography variant="body2">Credit line</Typography>
        <TextField
          size="small"
          value={trailer}
          disabled={!settings.enabled}
          onChange={(e) => setTrailer(e.target.value)}
          onBlur={() => trailer !== settings.trailer && void change({ trailer })}
          placeholder="Leave empty for no credit line"
          slotProps={{ htmlInput: { "aria-label": "Credit line", style: { fontFamily: "var(--oh-mono)", fontSize: 13 } } }}
          helperText="Added to each commit the agent makes. {model} becomes the chat's model."
          sx={{ maxWidth: 420 }}
        />
      </Box>
      <FormControlLabel
        sx={{ alignItems: "flex-start", mt: 1 }}
        control={
          <Switch
            checked={settings.remote}
            disabled={!settings.enabled}
            onChange={(e) => void change({ remote: e.target.checked })}
          />
        }
        label={
          <Box>
            <Typography variant="body2">Offer push and pull requests</Typography>
            <Typography variant="body2" color="text.secondary">
              git_push and open_pull_request always ask first, never force, and never push main or master.{" "}
              {gh
                ? "Pull requests open as drafts with the GitHub CLI you're signed in to."
                : "Pull requests need the GitHub CLI (gh), which wasn't found."}
            </Typography>
          </Box>
        }
      />
      {error && (
        <Typography variant="body2" color="error" sx={{ mt: 1 }}>
          {error}
        </Typography>
      )}
    </Box>
  );
}
