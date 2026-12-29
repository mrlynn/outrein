import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import FolderIcon from "@mui/icons-material/CreateNewFolderOutlined";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, formatBytes, type DownloadedExtra, type LocalModel, type LocalScan, type ModelEntry } from "../api";
import { EmptyNote, ErrorNote, FitPill } from "../components/learn";
import { EYEBROW_SX } from "../ui/surfaces";
import { ListRow } from "./controls";
import type { DeleteTarget } from "./DeleteModel";
import { deleteKey, extraLabel, sourceLabel, type Device } from "./hub";
import { Monogram } from "./marks";
import { quantNote, versionFit } from "./versions";

export type DevicePick = { kind: "ready"; model: ModelEntry } | { kind: "found"; model: LocalModel } | { kind: "extra"; model: DownloadedExtra };

export const pickId = (pick: DevicePick) => (pick.kind === "ready" ? pick.model.key : pick.model.id);

/** What Delete would delete, or null when that's another app's business. */
export function deleteTarget(pick: DevicePick): DeleteTarget | null {
  if (pick.kind === "extra") return pick.model.neededBy.length ? null : { kind: "extra", extra: pick.model };
  const key = deleteKey(pick);
  return key ? { kind: "model", key, name: pick.model.name, sizeBytes: pick.kind === "ready" ? pick.model.size : pick.model.sizeBytes } : null;
}

/** Everything on this Mac: ready to chat, found on disk, and found but not runnable. */
export function DeviceList({
  device,
  extras,
  scan,
  query,
  selected,
  onSelect,
  onAddFolder,
}: {
  device: Device;
  extras: DownloadedExtra[];
  scan: LocalScan | null;
  query: string;
  selected: string | null;
  onSelect: (pick: DevicePick) => void;
  onAddFolder: () => void;
}) {
  const q = query.trim().toLowerCase();
  const hit = (m: { name: string }) => !q || m.name.toLowerCase().includes(q);
  const ready = device.ready.filter(hit);
  const found = device.found.filter(hit);
  const blocked = device.blocked.filter(hit);
  const others = extras.filter(hit);
  const looked = [...new Set((scan?.folders ?? []).filter((f) => f.found).map((f) => sourceLabel(f.source)))];
  const foundRow = (model: LocalModel) => (
    <ListRow
      key={model.id}
      selected={model.id === selected}
      label={`${model.name}, found in ${sourceLabel(model.source)}`}
      onSelect={() => onSelect({ kind: "found", model })}
    >
      <Monogram name={model.name} />
      <Names name={model.name} meta={[sourceLabel(model.source), model.quant ?? model.format.toUpperCase()]} />
      <Size bytes={model.sizeBytes} />
    </ListRow>
  );
  return (
    <>
      {ready.length > 0 && (
        <Group title="Ready to chat">
          {ready.map((model) => (
            <ListRow
              key={model.key}
              selected={model.key === selected}
              label={`${model.name}, in ${model.backendName}`}
              onSelect={() => onSelect({ kind: "ready", model })}
            >
              <Monogram name={model.name} />
              <Names name={model.name} meta={[model.backendName, model.parameterSize, model.quantization]} />
              <Size bytes={model.size} />
            </ListRow>
          ))}
        </Group>
      )}
      {found.length > 0 && <Group title="Found on this Mac">{found.map(foundRow)}</Group>}
      {blocked.length > 0 && <Group title="Can't run built-in yet">{blocked.map(foundRow)}</Group>}
      {others.length > 0 && (
        <Group title="Also downloaded">
          {others.map((model) => (
            <ListRow
              key={model.id}
              selected={model.id === selected}
              label={`${model.name}, ${extraLabel(model).toLowerCase()}`}
              onSelect={() => onSelect({ kind: "extra", model })}
            >
              <Monogram name={model.name} />
              <Names name={model.name} meta={[extraLabel(model)]} />
              <Size bytes={model.sizeBytes} />
            </ListRow>
          ))}
        </Group>
      )}
      {ready.length + found.length + blocked.length + others.length === 0 && (
        <EmptyNote
          title={q ? "Nothing matched" : "No models here yet"}
          body={q ? "Try a shorter name." : "Discover has models that fit this Mac. Downloads land here."}
        />
      )}
      <Box sx={{ px: 1.25, pt: 1 }}>
        {looked.length > 0 && (
          <Typography sx={{ fontSize: 13, lineHeight: 1.5, color: "var(--oh-label-2)" }}>Looked in {looked.join(", ")}.</Typography>
        )}
        <Button variant="text" startIcon={<FolderIcon />} onClick={onAddFolder} sx={{ px: 0 }}>
          Look in another folder…
        </Button>
      </Box>
    </>
  );
}

function Group({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <Box component="section" aria-label={title} sx={{ mb: 2.5 }}>
      <Typography component="h2" sx={{ ...EYEBROW_SX, px: 1.25, mb: 0.75 }}>
        {title}
      </Typography>
      {children}
    </Box>
  );
}

function Names({ name, meta }: { name: string; meta: (string | null)[] }) {
  return (
    <Box sx={{ flex: 1, minWidth: 0 }}>
      <Typography noWrap title={name} sx={{ fontSize: 15, fontWeight: 600, letterSpacing: "-0.005em" }}>
        {name}
      </Typography>
      <Typography noWrap sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
        {meta.filter(Boolean).join(" · ")}
      </Typography>
    </Box>
  );
}

function Size({ bytes }: { bytes: number }) {
  return (
    <Typography sx={{ fontSize: 13, fontWeight: 600, fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>{formatBytes(bytes)}</Typography>
  );
}

/** Why something is on the disk, for what Outrein downloaded beside the chat models. */
function extraNote(e: DownloadedExtra): string {
  switch (e.kind) {
    case "unfinished":
      return e.busy ? "It's downloading now." : "This download stopped before it finished. Start it again to carry on from here, or delete what came down.";
    case "table":
      return e.neededBy.length
        ? `${e.neededBy.join(" and ")} can't run without it. It is deleted with the last model that needs it.`
        : "No model here needs it any more.";
    case "image":
      return "Makes images on this Mac. Settings › Images chooses which one is used.";
    case "listening":
      return "Outrein uses it to write down what is said on a call.";
    case "voice":
      return "Pip speaks with it. Without it, he uses a voice that macOS has.";
  }
}

const APPS = ["lmstudio", "jan", "gpt4all", "omlx"];

/** Who to turn to for a model Outrein doesn't delete. */
function whoseNote(pick: DevicePick): string | null {
  if (pick.kind === "extra" || deleteKey(pick)) return null;
  if (pick.kind === "ready") return `${pick.model.backendName} keeps this model. Delete it there to free its space.`;
  const label = sourceLabel(pick.model.source);
  return APPS.includes(pick.model.source)
    ? `${label} downloaded this one, so Outrein leaves it alone. Delete it in ${label} to free its space.`
    : "Outrein didn't download this one, so it leaves it alone. Delete it in Finder to free its space.";
}

/** A model on this Mac that has no model card: where it is, and the way to use it. */
export function DeviceDetail({
  pick,
  budgetGb,
  onChat,
  onAdopted,
  onDelete,
}: {
  pick: DevicePick;
  budgetGb: number | null;
  onChat?: (key: string) => void;
  /** The engine took a model in; the lists should be read again. */
  onAdopted: () => void;
  onDelete: (target: DeleteTarget) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const found = pick.kind === "found" ? pick.model : null;
  const bytes = pick.kind === "ready" ? pick.model.size : pick.model.sizeBytes;
  const extra = pick.kind === "extra" ? pick.model : null;
  const quant = pick.kind === "ready" ? pick.model.quantization : (found?.quant ?? null);
  const where = pick.kind === "ready" ? pick.model.backendName : found ? sourceLabel(found.source) : extraLabel(pick.model as DownloadedExtra);
  const target = deleteTarget(pick);
  const whose = whoseNote(pick);

  const adopt = async (model: LocalModel) => {
    setBusy(true);
    setError(null);
    try {
      const name = await api.adoptLocalModel(model.id);
      onAdopted();
      onChat?.(`engine::${name}`);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Box component="section" aria-label={pick.model.name} sx={{ flex: 1, minWidth: 0, overflowY: "auto", px: 4, pt: 2, pb: 6 }}>
      <Typography component="h2" className="oh-display" sx={{ fontSize: 28, fontWeight: 600, letterSpacing: "-0.02em", lineHeight: 1.2, mb: 1, overflowWrap: "anywhere" }}>
        {pick.model.name}
      </Typography>
      <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 2.5, fontSize: 15, color: "var(--oh-label-2)" }}>
        {[where, quant, formatBytes(bytes)].filter((x) => x && x !== "—").join(" · ")}
        {!extra && <FitPill fit={versionFit(bytes, budgetGb)} />}
      </Box>
      {error && <ErrorNote>{error}</ErrorNote>}
      <Typography sx={{ fontSize: 16, lineHeight: 1.5, maxWidth: 560, mb: 2 }}>
        {extra
          ? extraNote(extra)
          : pick.kind === "ready"
          ? `Ready to use through ${pick.model.backendName === "Built-in" ? "Outrein's built-in engine" : pick.model.backendName}.`
          : (found?.problem ??
            "Already downloaded. Outrein's built-in engine can run this same file, with no second copy on disk.")}
      </Typography>
      <Box sx={{ display: "flex", gap: 1, mb: 3 }}>
        {pick.kind === "ready" && onChat && (
          <Button variant="contained" onClick={() => onChat(pick.model.key)}>
            Chat with it
          </Button>
        )}
        {found && !found.problem && (
          <Button variant="contained" disabled={busy} onClick={() => void adopt(found)}>
            {busy ? "Setting up…" : "Use in Outrein"}
          </Button>
        )}
        {found && (
          <Button variant="outlined" onClick={() => void revealItemInDir(found.path).catch((e: unknown) => setError(String(e)))}>
            Show in Finder
          </Button>
        )}
        {target && (
          <Button variant="outlined" color="error" disabled={busy || extra?.busy} onClick={() => onDelete(target)}>
            Delete…
          </Button>
        )}
      </Box>
      {whose && <Typography sx={{ fontSize: 14, lineHeight: 1.5, color: "var(--oh-label-2)", maxWidth: 560, mb: 1 }}>{whose}</Typography>}
      {quant && quantNote(quant) && <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mb: 1 }}>{quantNote(quant)}.</Typography>}
      {found && (
        <Typography sx={{ fontFamily: "var(--oh-mono)", fontSize: 13, color: "var(--oh-label-2)", overflowWrap: "anywhere", maxWidth: 640 }}>{found.path}</Typography>
      )}
    </Box>
  );
}
