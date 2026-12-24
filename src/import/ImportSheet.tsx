import { useMemo, useState, type DragEvent } from "react";
import { Box, Button, Dialog, FormControlLabel, LinearProgress, Switch, TextField, Typography } from "@mui/material";
import { Card, ErrorState } from "../components/design";
import { radius, space, typeScale } from "../design/tokens";
import { formatRange, type ImportOptions, type ImportPreview, type ImportProgress, type ImportSummary } from "./types";

export type ImportStep = "pick" | "preview" | "progress" | "done" | "error";

export interface ImportSheetApi {
  preview: (path: string) => Promise<ImportPreview>;
  run: (path: string, options: ImportOptions, onProgress: (p: ImportProgress) => void) => Promise<ImportSummary>;
  pickFile: () => Promise<string | null>;
}

interface Props {
  open: boolean;
  onClose: () => void;
  onOpenChats?: (ids: string[]) => void;
  api?: ImportSheetApi;
  /** Preview screens start on a given step with fixture data. */
  start?: ImportStep;
  previewData?: ImportPreview;
  summaryData?: ImportSummary;
  progressData?: ImportProgress;
  errorText?: string;
}

const PRIVACY = "Everything stays on this Mac. Outrein never uploads the export.";

export function ImportSheet({
  open,
  onClose,
  onOpenChats,
  api,
  start = "pick",
  previewData,
  summaryData,
  progressData,
  errorText,
}: Props) {
  const [step, setStep] = useState<ImportStep>(start);
  const [path, setPath] = useState<string | null>(previewData ? "export.zip" : null);
  const [preview, setPreview] = useState<ImportPreview | null>(previewData ?? null);
  const [summary, setSummary] = useState<ImportSummary | null>(summaryData ?? null);
  const [progress, setProgress] = useState<ImportProgress>(progressData ?? { done: 0, total: 0, title: "" });
  const [error, setError] = useState<string | null>(errorText ?? null);
  const [scope, setScope] = useState<"all" | "pick">("all");
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [query, setQuery] = useState("");
  const [makeFolder, setMakeFolder] = useState(true);
  const [learn, setLearn] = useState(false);
  const [drag, setDrag] = useState(false);

  const visibleTitles = useMemo(() => {
    if (!preview) return [];
    const q = query.trim().toLowerCase();
    return preview.titles.filter((t) => {
      if (q && !t.title.toLowerCase().includes(q)) return false;
      const day = t.updatedAt?.slice(0, 10) ?? "";
      if (from && day && day < from) return false;
      if (to && day && day > to) return false;
      return true;
    });
  }, [preview, query, from, to]);

  const reset = () => {
    setStep("pick");
    setPath(null);
    setPreview(null);
    setSummary(null);
    setError(null);
    setProgress({ done: 0, total: 0, title: "" });
  };

  const close = () => {
    reset();
    onClose();
  };

  const load = async (next: string) => {
    if (!api) return;
    setError(null);
    try {
      const data = await api.preview(next);
      setPath(next);
      setPreview(data);
      setStep("preview");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setStep("error");
    }
  };

  const choose = async () => {
    if (!api) return;
    const picked = await api.pickFile();
    if (picked) await load(picked);
  };

  const onDrop = async (e: DragEvent) => {
    e.preventDefault();
    setDrag(false);
    const file = e.dataTransfer.files[0] as File & { path?: string };
    const dropped = file?.path || file?.name;
    if (dropped) await load(dropped);
  };

  const startImport = async () => {
    if (!api || !path) return;
    setStep("progress");
    try {
      const result = await api.run(
        path,
        {
          from: scope === "pick" && from ? from : null,
          to: scope === "pick" && to ? to : null,
          query: scope === "pick" && query ? query : null,
          makeFolder,
          learn,
        },
        setProgress,
      );
      setSummary(result);
      setStep("done");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setStep("error");
    }
  };

  return (
    <Dialog open={open} onClose={close} maxWidth="sm" fullWidth aria-labelledby="import-title">
      <Box sx={{ p: `${space[5]}px`, display: "flex", flexDirection: "column", gap: 2 }}>
        <Box>
          <Typography id="import-title" sx={{ fontSize: typeScale.title2, fontWeight: 700 }}>
            Import from ChatGPT or Claude
          </Typography>
          <Typography sx={{ mt: 0.75, fontSize: typeScale.small, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
            {PRIVACY}
          </Typography>
        </Box>

        {step === "pick" && (
          <Box
            onDragOver={(e) => {
              e.preventDefault();
              setDrag(true);
            }}
            onDragLeave={() => setDrag(false)}
            onDrop={(e) => void onDrop(e)}
            sx={{
              border: `1.5px dashed ${drag ? "var(--oh-accent)" : "var(--oh-separator)"}`,
              borderRadius: `${radius.lg}px`,
              p: 3,
              textAlign: "center",
              bgcolor: drag ? "var(--oh-accent-soft)" : "var(--oh-fill)",
            }}
          >
            <Typography sx={{ fontSize: typeScale.body, fontWeight: 600, mb: 0.5 }}>Drop the export here</Typography>
            <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)", mb: 2 }}>
              The zip from ChatGPT or Claude, the extracted folder, or conversations.json.
            </Typography>
            <Button variant="contained" onClick={() => void choose()}>
              Choose a file…
            </Button>
          </Box>
        )}

        {step === "preview" && preview && (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
            <Card>
              <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)" }}>{preview.sourceLabel}</Typography>
              <Typography sx={{ fontSize: typeScale.title3, fontWeight: 700, mt: 0.25 }}>
                {preview.chats} chats
                {preview.projects ? ` · ${preview.projects} projects` : ""}
              </Typography>
              <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)", mt: 0.5 }}>
                {formatRange(preview.earliest, preview.latest)}
                {preview.skipped ? ` · ${preview.skipped} could not be read` : ""}
              </Typography>
            </Card>
            <Box sx={{ display: "flex", gap: 1 }}>
              <Button variant={scope === "all" ? "contained" : "outlined"} onClick={() => setScope("all")}>
                All chats
              </Button>
              <Button variant={scope === "pick" ? "contained" : "outlined"} onClick={() => setScope("pick")}>
                Pick some
              </Button>
            </Box>
            {scope === "pick" && (
              <Box sx={{ display: "flex", flexDirection: "column", gap: 1 }}>
                <TextField size="small" label="Search titles" value={query} onChange={(e) => setQuery(e.target.value)} />
                <Box sx={{ display: "flex", gap: 1 }}>
                  <TextField size="small" type="date" label="From" value={from} onChange={(e) => setFrom(e.target.value)} slotProps={{ inputLabel: { shrink: true } }} />
                  <TextField size="small" type="date" label="To" value={to} onChange={(e) => setTo(e.target.value)} slotProps={{ inputLabel: { shrink: true } }} />
                </Box>
                <Typography sx={{ fontSize: typeScale.caption, color: "var(--oh-label-2)" }}>
                  {visibleTitles.length} chats match
                </Typography>
              </Box>
            )}
            <FormControlLabel
              sx={{ alignItems: "flex-start", m: 0, gap: 1.25 }}
              control={<Switch checked={makeFolder} onChange={(e) => setMakeFolder(e.target.checked)} />}
              label={
                <Typography sx={{ pt: 0.6, fontSize: typeScale.body }}>
                  Put them in a folder named Imported from {preview.sourceLabel}
                </Typography>
              }
            />
            <Box>
              <FormControlLabel
                sx={{ alignItems: "flex-start", m: 0, gap: 1.25 }}
                control={<Switch checked={learn} onChange={(e) => setLearn(e.target.checked)} />}
                label={
                  <Box sx={{ pt: 0.6 }}>
                    <Typography sx={{ fontSize: typeScale.body }}>Let dreaming learn from this history</Typography>
                    <Typography sx={{ fontSize: typeScale.caption, color: "var(--oh-label-2)", mt: 0.25 }}>
                      Off by default. Dreaming reads recent chats overnight. These imported chats stay out of that unless you turn this on.
                    </Typography>
                  </Box>
                }
              />
            </Box>
            {preview.problems[0] && (
              <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)" }}>{preview.problems[0]}</Typography>
            )}
            <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1 }}>
              <Button onClick={close}>Cancel</Button>
              <Button variant="contained" onClick={() => void startImport()}>
                Import
              </Button>
            </Box>
          </Box>
        )}

        {step === "progress" && (
          <Box>
            <Typography sx={{ fontSize: typeScale.body, mb: 1 }}>
              {progress.title || "Importing…"}
            </Typography>
            <LinearProgress
              variant={progress.total ? "determinate" : "indeterminate"}
              value={progress.total ? (progress.done / progress.total) * 100 : 0}
            />
            <Typography sx={{ mt: 1, fontSize: typeScale.small, color: "var(--oh-label-2)" }}>
              {progress.total ? `${progress.done} of ${progress.total}` : "Reading the export"}
            </Typography>
          </Box>
        )}

        {step === "done" && summary && (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
            <Typography sx={{ fontSize: typeScale.body }}>{summary.summary}</Typography>
            <Typography sx={{ fontSize: typeScale.small, color: "var(--oh-label-2)" }}>
              You can continue any imported chat with a model on this Mac.
            </Typography>
            <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1 }}>
              <Button onClick={close}>Close</Button>
              <Button
                variant="contained"
                onClick={() => {
                  onOpenChats?.(summary.conversationIds);
                  close();
                }}
              >
                Open imported chats
              </Button>
            </Box>
          </Box>
        )}

        {step === "error" && (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
            <ErrorState>{error ?? "The export could not be read."}</ErrorState>
            <Box sx={{ display: "flex", justifyContent: "flex-end", gap: 1 }}>
              <Button onClick={close}>Close</Button>
              <Button variant="contained" onClick={reset}>
                Try another file
              </Button>
            </Box>
          </Box>
        )}
      </Box>
    </Dialog>
  );
}
