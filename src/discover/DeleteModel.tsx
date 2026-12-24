import { useEffect, useState } from "react";
import { Button, Dialog, DialogActions, DialogContent, DialogTitle, Typography } from "@mui/material";
import { api, formatBytes, type DownloadedExtra, type ModelRemoval } from "../api";
import { ErrorNote } from "../components/learn";
import { engineDownload } from "../ui/engineDownload";
import { sourceLabel } from "./hub";

/** What to delete: a model by its key, or something else Outrein downloaded. */
export type DeleteTarget = { kind: "model"; key: string; name: string; sizeBytes: number } | { kind: "extra"; extra: DownloadedExtra };

const isEngine = (key: string) => key.startsWith("engine::");
const list = (names: string[]) => (names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`);

/** What deleting a model does to the disk and to others, one sentence or two each. */
export function removalLines(key: string, sizeBytes: number, r: ModelRemoval): string[] {
  const lines: string[] = [];
  if (r.freedBytes === null) {
    lines.push(`This frees up to ${formatBytes(sizeBytes)} where Ollama keeps its models.`);
  } else if (!r.shared) {
    lines.push(`This frees ${formatBytes(r.freedBytes)}. You can download it again later.`);
  } else {
    const who = r.keepers.map((k) => (k.source === "engine" ? `the built-in engine (${k.name})` : `${sourceLabel(k.source)} (${k.name})`));
    const same = who.length
      ? `${list(who).replace(/^the/, "The")} ${who.length === 1 ? "uses" : "use"} the same file and ${who.length === 1 ? "keeps" : "keep"} it`
      : "The same file is also somewhere else on this Mac, and it stays there";
    lines.push(r.freedBytes > 0 ? `This frees ${formatBytes(r.freedBytes)}. ${same}, so the rest stays on the disk.` : `${same}, so this frees no space.`);
  }
  if (r.tableBytes > 0) lines.push(`That includes a ${formatBytes(r.tableBytes)} lookup table no other model needs.`);
  if (!isEngine(key)) lines.push("This deletes it from Ollama itself, so other apps that use Ollama lose it too.");
  if (r.usedBy.length) lines.push(`${list(r.usedBy)} ${r.usedBy.length === 1 ? "is" : "are"} set to use it, and will need another model.`);
  return lines;
}

function extraLine(e: DownloadedExtra): string {
  const frees = `This frees ${formatBytes(e.sizeBytes)}.`;
  switch (e.kind) {
    case "unfinished":
      return `${frees} The download will start from the beginning next time.`;
    case "listening":
      return `${frees} Outrein downloads it again the next time you ask it to listen to a call.`;
    default:
      return `${frees} You can download it again later.`;
  }
}

/** Says what deleting would free and who still uses the model, then deletes it. */
export function DeleteModelDialog({
  target,
  onClose,
  onDeleted,
  fixture,
}: {
  /** Closed when null. */
  target: DeleteTarget | null;
  onClose: () => void;
  onDeleted: () => void;
  fixture?: ModelRemoval;
}) {
  const [removal, setRemoval] = useState<ModelRemoval | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  // Kept while the dialog fades out, so its words don't vanish first.
  const [shown, setShown] = useState(target);
  if (target && target !== shown) setShown(target);

  useEffect(() => {
    setError(null);
    setDeleting(false);
    if (!target) return;
    setRemoval(fixture ?? null);
    if (target.kind !== "model" || fixture) return;
    let cancel = false;
    api.modelRemoval(target.key).then(
      (r) => !cancel && setRemoval(r),
      (e: unknown) => !cancel && setError(String(e)),
    );
    return () => {
      cancel = true;
    };
  }, [target, fixture]);

  if (!shown) return null;
  const name = shown.kind === "model" ? shown.name : shown.extra.name;
  const lines = shown.kind === "extra" ? [extraLine(shown.extra)] : removal ? removalLines(shown.key, shown.sizeBytes, removal) : null;
  const busy = shown.kind === "model" ? (removal?.busy ?? null) : null;

  const remove = async () => {
    setDeleting(true);
    setError(null);
    try {
      if (shown.kind === "model") await api.deleteModel(shown.key);
      else await api.deleteDownloadedExtra(shown.extra.id);
      // The card in the sidebar must not offer what is gone.
      engineDownload.forget(name);
      onDeleted();
      onClose();
    } catch (e) {
      setError(String(e));
      setDeleting(false);
    }
  };

  return (
    <Dialog open={!!target} onClose={() => !deleting && onClose()} maxWidth="xs" fullWidth aria-labelledby="delete-model-title">
      <DialogTitle id="delete-model-title" sx={{ fontSize: 17, overflowWrap: "anywhere" }}>
        Delete “{name}”?
      </DialogTitle>
      <DialogContent sx={{ display: "flex", flexDirection: "column", gap: 1.25 }}>
        {!lines && !error && <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>Checking what this frees…</Typography>}
        {lines?.map((line) => (
          <Typography key={line} sx={{ fontSize: 15, lineHeight: 1.5 }}>
            {line}
          </Typography>
        ))}
        {(error ?? busy) && <ErrorNote>{(error ?? busy)!}</ErrorNote>}
      </DialogContent>
      <DialogActions>
        <Button onClick={onClose} disabled={deleting}>
          Cancel
        </Button>
        <Button color="error" variant="contained" disableElevation disabled={deleting || !lines || !!busy} onClick={() => void remove()}>
          {deleting ? "Deleting…" : "Delete"}
        </Button>
      </DialogActions>
    </Dialog>
  );
}
