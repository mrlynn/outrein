import { useEffect, useState } from "react";
import {
  Box,
  Button,
  IconButton,
  MenuItem,
  Select,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableRow,
  TextField,
  Typography,
} from "@mui/material";
import DeleteIcon from "@mui/icons-material/DeleteOutlineRounded";
import { api, type CommandRule, type Permission } from "../api";

const mono = { fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", fontSize: 12 };

interface Props {
  /** Fixed rules for the preview and tests. Skips loading from the backend. */
  fixture?: CommandRule[];
}

/**
 * Pattern rules for shell commands, such as allow `npm test *` or deny `rm -rf*`.
 * They are checked before the run_shell permission above.
 */
export function CommandRulesSection({ fixture }: Props) {
  const [rules, setRules] = useState<CommandRule[]>(fixture ?? []);
  const [pattern, setPattern] = useState("");
  const [action, setAction] = useState<Permission>("allow");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (fixture) return;
    api.listCommandRules().then(setRules).catch(() => setRules([]));
  }, [fixture]);

  const add = async () => {
    if (!pattern.trim()) return;
    setError(null);
    try {
      const rule = await api.addCommandRule(pattern, action);
      setRules((list) => [...list.filter((r) => r.id !== rule.id), rule]);
      setPattern("");
    } catch (err) {
      setError(String(err));
    }
  };

  const change = async (rule: CommandRule, next: Permission) => {
    try {
      const saved = await api.addCommandRule(rule.pattern, next);
      setRules((list) => list.map((r) => (r.id === saved.id ? saved : r)));
    } catch (err) {
      setError(String(err));
    }
  };

  const remove = async (id: string) => {
    await api.removeCommandRule(id);
    setRules((list) => list.filter((r) => r.id !== id));
  };

  return (
    <Box sx={{ mt: 3 }}>
      <Typography variant="subtitle2">Shell command rules</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1 }}>
        Checked before the run_shell permission. <Box component="code" sx={mono}>*</Box> matches anything, so{" "}
        <Box component="code" sx={mono}>npm test *</Box> covers <Box component="code" sx={mono}>npm test</Box> with any arguments.
        In a line such as <Box component="code" sx={mono}>a &amp;&amp; b</Box>, a deny on any part wins, and allow needs every part
        allowed.
      </Typography>
      {rules.length > 0 && (
        <Table size="small" aria-label="Shell command rules">
          <TableHead>
            <TableRow>
              <TableCell>Pattern</TableCell>
              <TableCell width={140}>Action</TableCell>
              <TableCell width={48} />
            </TableRow>
          </TableHead>
          <TableBody>
            {rules.map((rule) => (
              <TableRow key={rule.id}>
                <TableCell sx={mono}>{rule.pattern}</TableCell>
                <TableCell>
                  <Select
                    size="small"
                    fullWidth
                    value={rule.action}
                    onChange={(e) => change(rule, e.target.value as Permission)}
                    aria-label={`Action for ${rule.pattern}`}
                  >
                    <MenuItem value="allow">Allow</MenuItem>
                    <MenuItem value="ask">Ask</MenuItem>
                    <MenuItem value="deny">Deny</MenuItem>
                  </Select>
                </TableCell>
                <TableCell>
                  <IconButton size="small" aria-label={`Remove ${rule.pattern}`} onClick={() => remove(rule.id)}>
                    <DeleteIcon fontSize="small" />
                  </IconButton>
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      <Box
        component="form"
        sx={{ display: "flex", gap: 1, mt: 1, alignItems: "flex-start" }}
        onSubmit={(e) => {
          e.preventDefault();
          void add();
        }}
      >
        <TextField
          size="small"
          fullWidth
          placeholder="npm test *"
          value={pattern}
          onChange={(e) => setPattern(e.target.value)}
          slotProps={{ htmlInput: { "aria-label": "New command pattern", spellCheck: false, style: mono } }}
          error={!!error}
          helperText={error ?? undefined}
        />
        <Select size="small" value={action} onChange={(e) => setAction(e.target.value as Permission)} sx={{ width: 120 }} aria-label="Action for new rule">
          <MenuItem value="allow">Allow</MenuItem>
          <MenuItem value="ask">Ask</MenuItem>
          <MenuItem value="deny">Deny</MenuItem>
        </Select>
        <Button type="submit" variant="outlined" disabled={!pattern.trim()}>
          Add rule
        </Button>
      </Box>
    </Box>
  );
}
