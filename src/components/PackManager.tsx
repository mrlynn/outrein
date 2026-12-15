import { useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import type { PackInfo } from "../api";

export function PackManager({
  packs,
  error,
  pending,
  onToggle,
  onUpdate,
  onRemove,
  onPreviewFolder,
  onImportFolder,
  onDismissPreview,
  onImportGit,
  startAdding = false,
}: {
  packs: PackInfo[];
  error?: string | null;
  pending?: PackInfo | null;
  onToggle: (id: string, enabled: boolean) => void;
  onUpdate: (id: string) => void;
  onRemove: (id: string) => void;
  onPreviewFolder: (path: string) => void;
  onImportFolder: () => void;
  onDismissPreview: () => void;
  onImportGit: (url: string) => void;
  startAdding?: boolean;
}) {
  const [adding, setAdding] = useState(startAdding);
  const [folder, setFolder] = useState("");
  const [url, setUrl] = useState("");
  const [trustGit, setTrustGit] = useState(false);
  return (
    <Box>
      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1.5, mb: 1 }}>
        <Typography component="h2" sx={{ fontSize: 19, fontWeight: 650, flex: 1 }}>
          Probe packs
        </Typography>
        <Button variant="text" aria-expanded={adding} onClick={() => setAdding((on) => !on)}>
          Add a pack
        </Button>
      </Box>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mb: 2, maxWidth: 680, lineHeight: 1.45 }}>
        A pack is a folder of probes: a name, a version, and a line about what each probe teaches. Packs are JSON and TOML only. OpenHarness never runs code from a pack you import. A probe that checks code uses the app’s own Python checker, inside the sandbox it already uses.
      </Typography>
      {error && (
        <Typography role="alert" sx={{ fontSize: 15, color: "var(--oh-red)", mb: 1.5 }}>
          {error}
        </Typography>
      )}
      {adding && (
        <Box sx={{ mb: 2.5, p: 2, borderRadius: "var(--oh-radius-md)", bgcolor: "var(--oh-fill)", maxWidth: 680 }}>
          <Typography sx={{ fontSize: 15, fontWeight: 650, mb: 1 }}>From a folder</Typography>
          <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap" }}>
            <Box
              component="input"
              aria-label="Pack folder"
              value={folder}
              onChange={(event) => setFolder(event.target.value)}
              placeholder="Path to a pack folder"
              sx={fieldSx}
            />
            <Button variant="outlined" disabled={!folder.trim()} onClick={() => onPreviewFolder(folder.trim())}>
              Check folder
            </Button>
          </Box>
          <Typography sx={{ fontSize: 15, fontWeight: 650, mt: 2, mb: 1 }}>From a Git URL</Typography>
          <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap" }}>
            <Box
              component="input"
              aria-label="Git URL"
              value={url}
              onChange={(event) => {
                setUrl(event.target.value);
                setTrustGit(false);
              }}
              placeholder="https://example.com/probes.git"
              sx={fieldSx}
            />
            <Button variant="outlined" disabled={!url.trim()} onClick={() => setTrustGit(true)}>
              Review Git import
            </Button>
          </Box>
          {trustGit && (
            <Trust
              title={`Clone ${url.trim()}?`}
              body="OpenHarness will clone this repository into your packs folder, then keep it only if the manifest and the probes are JSON or TOML. It will not run code from the pack. If the pack is not valid, the clone is deleted and nothing is enabled."
              confirm="Clone and validate"
              onCancel={() => setTrustGit(false)}
              onConfirm={() => {
                setTrustGit(false);
                onImportGit(url.trim());
              }}
            />
          )}
        </Box>
      )}
      {pending && (
        <Trust
          title={`Import ${pending.name}?`}
          body={`${pending.author} · version ${pending.version} · ${pending.probeCount} probes. ${pending.probes
            .slice(0, 3)
            .map((probe) => probe.teaches)
            .join(" ")} OpenHarness will copy the folder and will not run code from it.`}
          confirm="Import pack"
          onCancel={onDismissPreview}
          onConfirm={onImportFolder}
        />
      )}
      <Box component="ul" aria-label="Installed packs" sx={{ listStyle: "none", m: 0, p: 0, display: "flex", flexDirection: "column", gap: 1.25 }}>
        {packs.map((pack) => (
          <Box
            component="li"
            key={pack.id}
            sx={{
              px: 2,
              py: 1.5,
              borderRadius: "var(--oh-radius-md)",
              boxShadow: "var(--oh-shadow-card)",
              bgcolor: "var(--oh-elevated)",
            }}
          >
            <Box sx={{ display: "flex", alignItems: "center", gap: 1.5 }}>
              <Box sx={{ flex: 1, minWidth: 0 }}>
                <Typography sx={{ fontSize: 17, fontWeight: 650 }}>
                  {pack.name}
                  <Box component="span" sx={{ fontWeight: 500, color: "var(--oh-label-2)" }}>
                    {` ${pack.version}`}
                  </Box>
                </Typography>
                <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
                  {pack.author} · {pack.probeCount} probes · {pack.enabled ? "enabled" : "disabled"}
                  {pack.gitUrl ? " · git" : ""}
                </Typography>
              </Box>
              <Box
                component="button"
                type="button"
                role="switch"
                aria-checked={pack.enabled}
                aria-label={`${pack.enabled ? "Disable" : "Enable"} ${pack.name}`}
                onClick={() => onToggle(pack.id, !pack.enabled)}
                sx={{
                  width: 44,
                  height: 26,
                  borderRadius: 99,
                  border: "1px solid var(--oh-separator)",
                  bgcolor: pack.enabled ? "var(--oh-accent)" : "var(--oh-fill-2)",
                  position: "relative",
                  cursor: "pointer",
                  flexShrink: 0,
                }}
              >
                <Box
                  sx={{
                    position: "absolute",
                    top: 2,
                    left: pack.enabled ? 20 : 2,
                    width: 20,
                    height: 20,
                    borderRadius: "50%",
                    bgcolor: "var(--oh-content)",
                  }}
                />
              </Box>
            </Box>
            <Box component="ul" sx={{ listStyle: "none", m: 0, mt: 1, p: 0 }}>
              {pack.probes.slice(0, 3).map((probe) => (
                <Typography component="li" key={probe.id} sx={{ fontSize: 15, color: "var(--oh-label-2)", lineHeight: 1.4 }}>
                  {probe.id}: {probe.teaches}
                </Typography>
              ))}
            </Box>
            <Box sx={{ display: "flex", gap: 1, mt: 1 }}>
              {pack.gitUrl && (
                <Button variant="text" onClick={() => onUpdate(pack.id)}>
                  Update {pack.name}
                </Button>
              )}
              <Button variant="text" disabled={pack.builtin} onClick={() => onRemove(pack.id)}>
                {pack.builtin ? "Built in" : `Remove ${pack.name}`}
              </Button>
            </Box>
          </Box>
        ))}
      </Box>
    </Box>
  );
}

function Trust({
  title,
  body,
  confirm,
  onConfirm,
  onCancel,
}: {
  title: string;
  body: string;
  confirm: string;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  return (
    <Box role="dialog" aria-label={title} sx={{ mt: 1.5, p: 1.5, borderRadius: "var(--oh-radius-sm)", bgcolor: "var(--oh-content)", boxShadow: "var(--oh-shadow-card)" }}>
      <Typography sx={{ fontSize: 16, fontWeight: 650 }}>{title}</Typography>
      <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)", mt: 0.5, lineHeight: 1.45 }}>{body}</Typography>
      <Box sx={{ display: "flex", gap: 1, mt: 1.25 }}>
        <Button variant="contained" onClick={onConfirm}>
          {confirm}
        </Button>
        <Button variant="text" onClick={onCancel}>
          Cancel
        </Button>
      </Box>
    </Box>
  );
}

const fieldSx = {
  flex: 1,
  minWidth: 220,
  font: "inherit",
  fontSize: 15,
  px: 1.25,
  py: 0.8,
  borderRadius: "var(--oh-radius-sm)",
  border: "0.5px solid var(--oh-separator)",
  bgcolor: "var(--oh-content)",
  color: "inherit",
};
