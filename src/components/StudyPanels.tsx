import { useEffect, useState, type ReactNode } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { save as saveDialog } from "@tauri-apps/plugin-dialog";
import {
  api,
  type BoardRow,
  type CardSummary,
  type Comparison,
  type ExperimentCard,
  type PackInfo,
} from "../api";
import { renderCardPng } from "../cards/png";
import { Leaderboard } from "./Leaderboard";
import { CardLibrary } from "./CardLibrary";
import { PackManager } from "./PackManager";

export function StudyPanels({
  tab,
  offline,
  boardFixture,
  cardsFixture,
  cardFixture,
  packsFixture,
  opened,
  packsStartAdding = false,
  revealEnergy = 0,
}: {
  tab: "board" | "cards" | "packs";
  offline: boolean;
  boardFixture?: BoardRow[];
  cardsFixture?: CardSummary[];
  cardFixture?: ExperimentCard | null;
  packsFixture?: PackInfo[];
  opened?: ExperimentCard | null;
  packsStartAdding?: boolean;
  revealEnergy?: number;
}) {
  const [rows, setRows] = useState<BoardRow[]>(boardFixture ?? []);
  const [cards, setCards] = useState<CardSummary[]>(cardsFixture ?? []);
  const [open, setOpen] = useState<ExperimentCard | null>(cardFixture ?? null);
  const [packs, setPacks] = useState<PackInfo[]>(packsFixture ?? []);
  const [pending, setPending] = useState<PackInfo | null>(null);
  const [pendingPath, setPendingPath] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [comparison, setComparison] = useState<Comparison | null>(null);

  useEffect(() => {
    if (opened) setOpen(opened);
  }, [opened]);

  useEffect(() => {
    if (offline) return;
    api.leaderboard().then(setRows).catch((err: unknown) => setError(String(err)));
    api.listCards().then(setCards).catch((err: unknown) => setError(String(err)));
    api.listPacks().then(setPacks).catch((err: unknown) => setError(String(err)));
  }, [offline]);

  const refreshCards = async () => {
    if (offline) return;
    setCards(await api.listCards());
  };

  const exportJson = async () => {
    if (!open) return;
    const text = offline ? JSON.stringify(open, null, 2) : await api.exportCard(open.id);
    await saveText(`${slug(open.title)}.json`, text);
  };

  const exportPng = async () => {
    if (!open) return;
    const url = renderCardPng(open);
    const bytes = dataUrlBytes(url);
    await saveBytes(`${slug(open.title)}.png`, bytes);
  };

  const rerun = async () => {
    if (!open || offline) {
      setError("Re-run uses the models on this machine. Open the card in the app to run it again.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const report = await api.rerunCard(open.id);
      if (report) setComparison(report.comparison);
    } catch (err) {
      setError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <Panel hidden={tab !== "board"}>
        <Leaderboard rows={rows} revealEnergy={revealEnergy} />
      </Panel>
      <Panel hidden={tab !== "cards"}>
        <CardLibrary
          cards={cards}
          open={open}
          comparison={comparison}
          busy={busy}
          error={error}
          onOpen={async (id) => {
            if (cardFixture && cardFixture.id === id) {
              setOpen(cardFixture);
              return;
            }
            if (offline) return;
            setError(null);
            setComparison(null);
            try {
              setOpen(await api.getCard(id));
            } catch (err) {
              setError(String(err));
            }
          }}
          onClose={() => {
            setOpen(null);
            setComparison(null);
          }}
          onImport={async (json) => {
            if (offline) {
              setError("Open a card from the app to import it.");
              return;
            }
            setError(null);
            try {
              const card = await api.importCard(json);
              setOpen(card);
              await refreshCards();
            } catch (err) {
              setError(String(err));
            }
          }}
          onExportJson={() => void exportJson()}
          onExportPng={() => void exportPng()}
          onRerun={() => void rerun()}
          onDelete={
            offline
              ? undefined
              : async (id) => {
                  await api.deleteCard(id);
                  if (open?.id === id) setOpen(null);
                  await refreshCards();
                }
          }
        />
      </Panel>
      <Panel hidden={tab !== "packs"}>
        <PackManager
          packs={packs}
          error={error}
          pending={pending}
          startAdding={packsStartAdding}
          onToggle={async (id, enabled) => {
            if (offline) {
              setPacks((current) => current.map((pack) => (pack.id === id ? { ...pack, enabled } : pack)));
              return;
            }
            await api.setPackEnabled(id, enabled);
            setPacks(await api.listPacks());
          }}
          onUpdate={async (id) => {
            if (offline) return;
            setError(null);
            try {
              await api.updatePack(id);
              setPacks(await api.listPacks());
            } catch (err) {
              setError(String(err));
            }
          }}
          onRemove={async (id) => {
            if (offline) {
              setPacks((current) => current.filter((pack) => pack.id !== id));
              return;
            }
            setError(null);
            try {
              await api.removePack(id);
              setPacks(await api.listPacks());
            } catch (err) {
              setError(String(err));
            }
          }}
          onPreviewFolder={async (path) => {
            if (offline) {
              setError("Checking a folder uses the app. The pack must be JSON and TOML only.");
              return;
            }
            setError(null);
            try {
              setPending(await api.previewPack(path));
              setPendingPath(path);
            } catch (err) {
              setPending(null);
              setError(String(err));
            }
          }}
          onDismissPreview={() => {
            setPending(null);
            setPendingPath(null);
          }}
          onImportFolder={async () => {
            if (!pendingPath || offline) return;
            setError(null);
            try {
              await api.importPackFolder(pendingPath);
              setPending(null);
              setPendingPath(null);
              setPacks(await api.listPacks());
            } catch (err) {
              setError(String(err));
            }
          }}
          onImportGit={async (url) => {
            if (offline) {
              setError("Git import clones into your packs folder from the app.");
              return;
            }
            setError(null);
            try {
              await api.importPackGit(url);
              setPacks(await api.listPacks());
            } catch (err) {
              setError(String(err));
            }
          }}
        />
      </Panel>
    </>
  );
}

function Panel({ hidden, children }: { hidden: boolean; children: ReactNode }) {
  return (
    <div role="tabpanel" hidden={hidden} style={{ display: hidden ? "none" : "block", flex: 1, minHeight: 0, overflowY: "auto" }}>
      <div style={{ maxWidth: 1040, width: "100%", margin: "0 auto", padding: "8px 40px 48px" }}>{children}</div>
    </div>
  );
}

function slug(title: string): string {
  const cleaned = title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
  return cleaned || "experiment-card";
}

async function saveText(filename: string, text: string) {
  const bytes = Array.from(new TextEncoder().encode(text));
  await saveBytes(filename, bytes);
}

async function saveBytes(filename: string, bytes: number[]) {
  if (isTauri()) {
    const path = await saveDialog({ defaultPath: filename });
    if (typeof path === "string" && path) await api.writeExport(path, bytes);
    return;
  }
  const blob = new Blob([new Uint8Array(bytes)]);
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  link.click();
  URL.revokeObjectURL(url);
}

function dataUrlBytes(dataUrl: string): number[] {
  const base64 = dataUrl.split(",")[1] ?? "";
  const binary = atob(base64);
  const bytes: number[] = [];
  for (let i = 0; i < binary.length; i += 1) bytes.push(binary.charCodeAt(i));
  return bytes;
}
