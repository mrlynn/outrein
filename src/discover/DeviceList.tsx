import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import FolderIcon from "@mui/icons-material/CreateNewFolderOutlined";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, type LocalModel, type LocalScan, type ModelEntry } from "../api";
import { EmptyNote, ErrorNote, FitPill, formatBytes } from "../components/learn";
import { EYEBROW_SX } from "../ui/surfaces";
import { ListRow } from "./controls";
import { sourceLabel, type Device } from "./hub";
import { Monogram } from "./marks";
import { quantNote, versionFit } from "./versions";

export type DevicePick = { kind: "ready"; model: ModelEntry } | { kind: "found"; model: LocalModel };

export const pickId = (pick: DevicePick) => (pick.kind === "ready" ? pick.model.key : pick.model.id);

/** Everything on this Mac: ready to chat, found on disk, and found but not runnable. */
export function DeviceList({
  device,
  scan,
  query,
  selected,
  onSelect,
  onAddFolder,
}: {
  device: Device;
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
      {ready.length + found.length + blocked.length === 0 && (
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

/** A model on this Mac that has no model card: where it is, and the way to use it. */
export function DeviceDetail({
  pick,
  budgetGb,
  onChat,
  onAdopted,
}: {
  pick: DevicePick;
  budgetGb: number | null;
  onChat?: (key: string) => void;
  /** The engine took a model in; the lists should be read again. */
  onAdopted: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const found = pick.kind === "found" ? pick.model : null;
  const bytes = pick.kind === "ready" ? pick.model.size : pick.model.sizeBytes;
  const quant = pick.kind === "ready" ? pick.model.quantization : pick.model.quant;
  const fit = versionFit(bytes, budgetGb);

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
        {[found ? sourceLabel(found.source) : (pick.model as ModelEntry).backendName, quant, formatBytes(bytes)].filter((x) => x && x !== "—").join(" · ")}
        <FitPill fit={fit} />
      </Box>
      {error && <ErrorNote>{error}</ErrorNote>}
      <Typography sx={{ fontSize: 16, lineHeight: 1.5, maxWidth: 560, mb: 2 }}>
        {pick.kind === "ready"
          ? `Ready to use through ${pick.model.backendName === "Built-in" ? "Outrein's built-in engine" : pick.model.backendName}.`
          : (pick.model.problem ??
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
      </Box>
      {quant && quantNote(quant) && <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mb: 1 }}>{quantNote(quant)}.</Typography>}
      {found && (
        <Typography sx={{ fontFamily: "var(--oh-mono)", fontSize: 13, color: "var(--oh-label-2)", overflowWrap: "anywhere", maxWidth: 640 }}>{found.path}</Typography>
      )}
    </Box>
  );
}
