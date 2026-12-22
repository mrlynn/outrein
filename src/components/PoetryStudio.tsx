import { useEffect, useMemo, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import { MeterStrip } from "./MeterStrip";
import { StoryMap } from "./StoryMap";
import { CARD_SX } from "../ui/surfaces";
import {
  artifactPayload,
  asMeterReport,
  stanzaMeter,
  stanzaText,
  type ArcEdit,
  type RecipeRunView,
  type StanzaMap,
} from "../recipes/types";

type Tab = "draft" | "map" | "arc";

export function PoetryStudio({
  view,
  onApprove,
  onReject,
  onRestore,
  onExport,
  onApproveStage,
  initialTab,
  tabNonce,
}: {
  view: RecipeRunView;
  onApprove?: (index: number, text?: string) => void;
  onReject?: (index: number) => void;
  onRestore?: (revisionId: string) => void;
  onExport?: (format: "sms" | "card") => void;
  onApproveStage?: () => void;
  initialTab?: Tab;
  tabNonce?: number;
}) {
  const pendingEdits = Array.isArray(view.pendingEdit?.edits) ? view.pendingEdit.edits : [];
  const [tab, setTab] = useState<Tab>(initialTab ?? (pendingEdits.length ? "arc" : "draft"));
  useEffect(() => {
    if (initialTab) setTab(initialTab);
  }, [initialTab, tabNonce]);
  const map = artifactPayload<StanzaMap>(view, "ShapedMap") ?? artifactPayload<StanzaMap>(view, "StanzaMap");
  const form = artifactPayload<{ initial_meter_report?: unknown; initialMeterReport?: unknown }>(view, "PoemForm");
  const draft = artifactPayload<{ meter_report?: unknown; meterReport?: unknown; lines?: string[] }>(view, "DraftScan");
  const report = useMemo(() => {
    const fromForm = asMeterReport(form?.initial_meter_report ?? form?.initialMeterReport);
    const fromDraft = asMeterReport(draft?.meter_report ?? draft?.meterReport);
    if (map?.stanzas?.length) {
      const lines = map.stanzas.flatMap((s) => stanzaMeter(s)?.lines ?? []);
      if (lines.length) {
        const first = stanzaMeter(map.stanzas[0]);
        return {
          detectedForm: first?.detectedForm ?? "common_meter",
          lines,
          rhyme: first?.rhyme ?? { scheme: "", status: "ok" as const, hint: "" },
          overall: first?.overall ?? "ok",
          hint: first?.hint ?? "",
        };
      }
    }
    return fromDraft ?? fromForm;
  }, [form, map, draft]);

  const edits = pendingEdits.filter((edit) => edit && typeof edit === "object");

  return (
    <Box sx={{ height: "100%", display: "flex", flexDirection: "column", minWidth: 0, bgcolor: "var(--oh-content)" }}>
      <Box sx={{ px: 2, pt: 1.75, pb: 1, borderBottom: "1px solid var(--oh-separator)" }}>
        <Typography sx={{ fontSize: 13, fontWeight: 600, letterSpacing: "0.12em", textTransform: "uppercase", color: "var(--oh-accent)" }}>
          Poetry Studio
        </Typography>
        <Box sx={{ display: "flex", gap: 0.5, mt: 1.25 }}>
          {(["draft", "map", "arc"] as Tab[]).map((id) => (
            <Button
              key={id}
              size="small"
              onClick={() => setTab(id)}
              sx={{
                textTransform: "none",
                borderRadius: "999px",
                px: 1.25,
                color: tab === id ? "var(--oh-label)" : "var(--oh-label-2)",
                bgcolor: tab === id ? "var(--oh-fill)" : "transparent",
              }}
            >
              {id === "draft" ? "Draft" : id === "map" ? "Story Map" : "Arc"}
            </Button>
          ))}
        </Box>
      </Box>
      <Box sx={{ flex: 1, minHeight: 0, overflowY: "auto", px: 2.5, py: 2 }}>
        {tab === "draft" && (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5, width: "100%" }}>
            {(map?.stanzas ?? []).map((s) => (
              <Box key={s.index} sx={{ ...CARD_SX, p: 1.5 }}>
                <Typography sx={{ whiteSpace: "pre-wrap", fontFamily: "var(--oh-font-display, ui-serif, Palatino, serif)", fontSize: 16, lineHeight: 1.5, mb: 1 }}>
                  {stanzaText(s)}
                </Typography>
                {stanzaMeter(s) && <MeterStrip report={stanzaMeter(s)!} />}
              </Box>
            ))}
            {!map?.stanzas?.length && report && (
              <Box sx={{ ...CARD_SX, p: 1.75 }}>
                <Typography sx={{ whiteSpace: "pre-wrap", fontFamily: "var(--oh-font-display, ui-serif, Palatino, serif)", fontSize: 16, lineHeight: 1.55, mb: 1.25 }}>
                  {report.lines.map((line) => line.text).join("\n")}
                </Typography>
                <MeterStrip report={report} />
              </Box>
            )}
            {!map?.stanzas?.length && !report && (
              <Typography sx={{ color: "var(--oh-label-2)", fontSize: 14, lineHeight: 1.5 }}>
                The draft will appear here with its meter strip as soon as a scan or a saved stanza lands.
              </Typography>
            )}
          </Box>
        )}
        {tab === "map" && map && <StoryMap map={map} />}
        {tab === "map" && !map && <Typography sx={{ color: "var(--oh-label-2)" }}>The Story Map fills in once stanzas are saved.</Typography>}
        {tab === "arc" && (
          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.25 }}>
            {edits.map((edit, i) => (
              <EditCard key={i} edit={edit} onApprove={onApprove} onReject={onReject} index={i} />
            ))}
            {!edits.length && (
              <Typography sx={{ color: "var(--oh-label-2)", fontSize: 14 }}>No edits waiting. Proposed cuts and moves will land here.</Typography>
            )}
            {view.run.status === "waiting_approval" && !edits.length && onApproveStage && (
              <Button variant="contained" onClick={onApproveStage} sx={{ textTransform: "none", alignSelf: "flex-start", borderRadius: "10px" }}>
                Approve this stage
              </Button>
            )}
            {view.revisions.length > 0 && (
              <Box sx={{ mt: 1 }}>
                <Typography sx={{ fontSize: 12, fontWeight: 600, letterSpacing: "0.12em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 0.75 }}>
                  Revisions
                </Typography>
                {view.revisions.map((r) => (
                  <Box key={r.id} sx={{ display: "flex", justifyContent: "space-between", gap: 1, py: 0.6 }}>
                    <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{r.rationale || r.actionType}</Typography>
                    {onRestore && (
                      <Button size="small" onClick={() => onRestore(r.id)} sx={{ textTransform: "none" }}>
                        Restore
                      </Button>
                    )}
                  </Box>
                ))}
              </Box>
            )}
          </Box>
        )}
      </Box>
      <Box sx={{ px: 2, py: 1.25, borderTop: "1px solid var(--oh-separator)", display: "flex", gap: 1 }}>
        <Button size="small" onClick={() => onExport?.("sms")} sx={{ textTransform: "none" }}>
          Copy for Messages
        </Button>
        <Button size="small" onClick={() => onExport?.("card")} sx={{ textTransform: "none" }}>
          Printable card
        </Button>
      </Box>
    </Box>
  );
}

function EditCard({
  edit,
  index,
  onApprove,
  onReject,
}: {
  edit: ArcEdit;
  index: number;
  onApprove?: (index: number, text?: string) => void;
  onReject?: (index: number) => void;
}) {
  const text = edit.proposed_text ?? edit.proposedText;
  const action = typeof edit.action === "string" && edit.action.trim() ? edit.action : "edit";
  const meter = asMeterReport(edit.meter_report);
  return (
    <Box sx={{ ...CARD_SX, p: 1.5 }}>
      <Typography sx={{ fontSize: 12, fontWeight: 600, letterSpacing: "0.08em", textTransform: "uppercase", color: "var(--oh-accent)" }}>
        {action.replace("_", " ")}
      </Typography>
      <Typography sx={{ fontSize: 14, mt: 0.5 }}>{edit.rationale}</Typography>
      {text && (
        <Typography sx={{ whiteSpace: "pre-wrap", mt: 1, fontFamily: "ui-serif, Palatino, serif", fontSize: 15 }}>{text}</Typography>
      )}
      {meter && (
        <Box sx={{ mt: 1 }}>
          <MeterStrip report={meter} compact />
        </Box>
      )}
      <Box sx={{ display: "flex", gap: 1, mt: 1.25 }}>
        <Button size="small" variant="contained" onClick={() => onApprove?.(index, text)} sx={{ textTransform: "none", borderRadius: "9px" }}>
          Approve
        </Button>
        <Button size="small" onClick={() => onReject?.(index)} sx={{ textTransform: "none" }}>
          Reject
        </Button>
      </Box>
    </Box>
  );
}
