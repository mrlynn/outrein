import { useEffect, useState } from "react";
import { Box, Button, Chip, Stack, TextField, Typography } from "@mui/material";
import AddIcon from "@mui/icons-material/Add";
import { api } from "../api";
import { cleanLabName, customWatchlist, setCustomWatchlist } from "./releases";

/**
 * Settings › Models: the labs whose newest Hugging Face uploads fill
 * Models › New releases. Saves as you go; an empty list means the default.
 */
export function ReleaseSourcesSection({ fixtureDefault }: { fixtureDefault?: string[] }) {
  const [defaults, setDefaults] = useState<string[]>(fixtureDefault ?? []);
  const [list, setList] = useState<string[] | null>(customWatchlist);
  const [draft, setDraft] = useState("");
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    if (fixtureDefault) return;
    api
      .releaseWatchlistDefault()
      .then(setDefaults)
      .catch(() => {});
  }, [fixtureDefault]);

  const shown = list ?? defaults;
  const save = (next: string[]) => {
    const same = next.length === defaults.length && next.every((n, i) => n === defaults[i]);
    setList(same ? null : next);
    setCustomWatchlist(same ? null : next);
  };
  const add = () => {
    const name = cleanLabName(draft);
    if (!name) {
      setProblem("Type a Hugging Face user or organisation, such as Qwen or mistralai.");
      return;
    }
    if (shown.some((n) => n.toLowerCase() === name.toLowerCase())) {
      setProblem(`${name} is already on the list.`);
      return;
    }
    setProblem(null);
    setDraft("");
    save([...shown, name]);
  };

  return (
    <Box sx={{ mt: 3 }}>
      <Typography sx={{ fontSize: 15, fontWeight: 600, mb: 0.5 }}>New releases</Typography>
      <Typography variant="body2" color="text.secondary" sx={{ mb: 1.5, maxWidth: 560 }}>
        Models › New releases lists the newest uploads from these Hugging Face labs, plus anything trending there and the
        newest Ollama library models. Releases from labs not on the list are marked community.
      </Typography>
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75, mb: 1.5 }} aria-label="Labs you follow" role="list">
        {shown.map((name) => (
          <Chip
            key={name}
            role="listitem"
            label={name}
            size="small"
            onDelete={shown.length > 1 ? () => save(shown.filter((n) => n !== name)) : undefined}
          />
        ))}
      </Box>
      <Stack direction="row" spacing={1} sx={{ alignItems: "flex-start" }}>
        <TextField
          size="small"
          label="Add a lab"
          placeholder="ServiceNow-AI"
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              add();
            }
          }}
          error={!!problem}
          helperText={problem ?? "A name or a huggingface.co link."}
          sx={{ maxWidth: 320, flex: 1 }}
        />
        <Button variant="outlined" startIcon={<AddIcon />} onClick={add} sx={{ height: 40 }}>
          Add
        </Button>
        {list && (
          <Button
            onClick={() => {
              setList(null);
              setCustomWatchlist(null);
            }}
            sx={{ height: 40 }}
          >
            Reset
          </Button>
        )}
      </Stack>
    </Box>
  );
}
