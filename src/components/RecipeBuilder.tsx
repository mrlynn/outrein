import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { Box, Button, Dialog, DialogActions, DialogContent, DialogTitle, IconButton, InputBase, Typography } from "@mui/material";
import LockIcon from "@mui/icons-material/LockOutlined";
import DragIndicatorIcon from "@mui/icons-material/DragIndicator";
import { Page } from "./learn";
import { CARD_SX } from "../ui/surfaces";
import { recipeIcon } from "./RecipesGallery";
import { RecipeStageProgress } from "./RecipeStageProgress";
import {
  RECIPE_ICONS,
  addStage,
  blankDocument,
  clearDraft,
  documentToPreview,
  documentsEqual,
  emptyStarterField,
  issueText,
  issuesFor,
  moveStage,
  previewValidate,
  readDraft,
  removeStage,
  slugOf,
  stageIdOf,
  writeDraft,
  type RecipeDocument,
  type RecipeDocumentStage,
  type RecipeIssue,
  type RecipeValidation,
} from "../recipes/document";
import { recipeDuration, recipeOrigin, recipeOutcome, recipeStages, recipeStarters, recipeSummary } from "../recipes/guide";
import type { RecipeInfo, RecipeStarter } from "../recipes/types";

const fieldSx = {
  width: "100%",
  px: 1.25,
  py: 0.85,
  borderRadius: "10px",
  bgcolor: "var(--oh-fill)",
  fontSize: 15,
  "&:focus-within": { outline: "3px solid var(--oh-accent-ring)" },
} as const;

function FieldIssue({ issues, field, show }: { issues: RecipeIssue[]; field: string; show: boolean }) {
  if (!show) return null;
  const hits = issuesFor(issues, field);
  if (!hits.length) return null;
  return (
    <Typography role="alert" sx={{ mt: 0.5, fontSize: 13, color: "var(--oh-red)", lineHeight: 1.4 }}>
      {issueText(hits[0])}
    </Typography>
  );
}

function Label({ htmlFor, children }: { htmlFor: string; children: string }) {
  return (
    <Typography component="label" htmlFor={htmlFor} sx={{ display: "block", fontSize: 13.5, fontWeight: 600, mb: 0.6 }}>
      {children}
    </Typography>
  );
}

export function RecipeBuilder({
  initial,
  editing,
  model,
  modelReady,
  validate,
  save,
  draftFromDescription,
  restoreDraft = true,
  onSaved,
  onCancel,
  onExport,
}: {
  initial?: RecipeDocument;
  editing?: boolean;
  model?: string | null;
  modelReady?: boolean;
  validate?: (doc: RecipeDocument) => Promise<RecipeValidation>;
  save?: (doc: RecipeDocument) => Promise<RecipeInfo>;
  draftFromDescription?: (description: string, model?: string | null) => Promise<RecipeDocument>;
  restoreDraft?: boolean;
  onSaved: (recipe: RecipeInfo) => void;
  onCancel: () => void;
  onExport?: () => void;
}) {
  const seed = initial ?? blankDocument();
  const restored = restoreDraft ? readDraft(seed.id) : null;
  const [doc, setDoc] = useState<RecipeDocument>(restored ?? seed);
  const [baseline, setBaseline] = useState<RecipeDocument>(seed);
  const [issues, setIssues] = useState<RecipeIssue[]>([]);
  const [ok, setOk] = useState(false);
  const [stageIndex, setStageIndex] = useState(0);
  const [more, setMore] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [leaving, setLeaving] = useState(false);
  const [undo, setUndo] = useState<{ stages: RecipeDocumentStage[]; index: number } | null>(null);
  const [fromText, setFromText] = useState("");
  const [drafting, setDrafting] = useState(false);
  const [draftNote, setDraftNote] = useState<string | null>(null);
  const [showIssues, setShowIssues] = useState(!!editing && !seed.name.trim());
  const dragFrom = useRef<number | null>(null);
  const stageNodes = useRef<(HTMLElement | null)[]>([]);
  const dirty = !documentsEqual(doc, baseline);
  const focusStage = (index: number) => {
    window.requestAnimationFrame(() => stageNodes.current[index]?.focus());
  };
  const preview = useMemo(() => documentToPreview(doc), [doc]);
  const stage = doc.stages[stageIndex] ?? doc.stages[0];

  const patch = (part: Partial<RecipeDocument>) => {
    setShowIssues(true);
    setDoc((current) => ({ ...current, ...part }));
  };
  const patchStage = (index: number, part: Partial<RecipeDocumentStage>) => {
    setShowIssues(true);
    setDoc((current) => ({
      ...current,
      stages: current.stages.map((item, i) => (i === index ? { ...item, ...part } : item)),
    }));
  };

  useEffect(() => {
    const timer = window.setTimeout(() => writeDraft(doc), 280);
    return () => window.clearTimeout(timer);
  }, [doc]);

  useEffect(() => {
    const local = previewValidate(doc);
    setIssues(local.issues);
    setOk(local.ok);
    let live = true;
    const timer = window.setTimeout(() => {
      const run = validate ?? (async (next: RecipeDocument) => previewValidate(next));
      void run(doc)
        .then((report) => {
          if (!live) return;
          setIssues(report.issues ?? []);
          setOk(!!report.ok);
        })
        .catch((e: unknown) => {
          if (!live) return;
          const fallback = previewValidate(doc);
          setIssues(fallback.issues);
          setOk(fallback.ok);
          setError(String(e).replace(/^Error: /, ""));
        });
    }, 180);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [doc, validate]);

  useEffect(() => {
    if (stageIndex >= doc.stages.length) setStageIndex(Math.max(0, doc.stages.length - 1));
  }, [doc.stages.length, stageIndex]);

  const requestLeave = () => {
    if (dirty) setLeaving(true);
    else onCancel();
  };

  const commit = async () => {
    if (!ok || busy) {
      setShowIssues(true);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const saved = save ? await save(doc) : documentToPreview({ ...doc, id: doc.id || `user.${Date.now()}` });
      clearDraft(doc.id);
      clearDraft(saved.id);
      setBaseline({ ...doc, id: saved.id });
      onSaved(saved);
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        void commit();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const onStageKey = (event: KeyboardEvent, index: number) => {
    if (event.altKey && event.key === "ArrowDown") {
      event.preventDefault();
      const next = Math.min(doc.stages.length - 1, index + 1);
      setDoc((current) => ({ ...current, stages: moveStage(current.stages, index, next) }));
      setStageIndex(next);
      focusStage(next);
    } else if (event.altKey && event.key === "ArrowUp") {
      event.preventDefault();
      const next = Math.max(0, index - 1);
      setDoc((current) => ({ ...current, stages: moveStage(current.stages, index, next) }));
      setStageIndex(next);
      focusStage(next);
    } else if (event.key === "ArrowDown") {
      event.preventDefault();
      const next = Math.min(doc.stages.length - 1, index + 1);
      setStageIndex(next);
      focusStage(next);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      const next = Math.max(0, index - 1);
      setStageIndex(next);
      focusStage(next);
    } else if (event.key === "Delete" || event.key === "Backspace") {
      if ((event.target as HTMLElement).tagName === "INPUT" || (event.target as HTMLElement).tagName === "TEXTAREA") return;
      event.preventDefault();
      deleteStage(index);
    }
  };

  const deleteStage = (index: number) => {
    if (doc.stages.length <= 1) return;
    setUndo({ stages: doc.stages, index });
    setDoc((current) => ({ ...current, stages: removeStage(current.stages, index) }));
    setStageIndex(Math.max(0, index - 1));
    focusStage(Math.max(0, index - 1));
  };

  const runDraft = async () => {
    if (!fromText.trim()) return;
    if (!modelReady || !draftFromDescription) {
      setDraftNote("No model is running. Start one, then try again.");
      return;
    }
    setDrafting(true);
    setDraftNote(null);
    try {
      const drafted = await draftFromDescription(fromText.trim(), model);
      setDoc({ ...drafted, id: doc.id });
      setStageIndex(0);
      setDraftNote("The draft is in the form. Edit anything, then Save.");
    } catch (e) {
      setDraftNote(String(e).replace(/^Error: /, ""));
    } finally {
      setDrafting(false);
    }
  };

  const Icon = recipeIcon(preview.icon);

  return (
    <Page
      title={editing ? "Edit recipe" : "New recipe"}
      subtitle="Write the path someone will follow. The card and overview update as you type. Nothing is kept until you Save."
      actions={
        <Box sx={{ display: "flex", gap: 0.5, flexWrap: "wrap", justifyContent: "flex-end" }}>
          <Button onClick={requestLeave} sx={{ textTransform: "none" }}>
            Cancel
          </Button>
          {onExport && (
            <Button onClick={onExport} sx={{ textTransform: "none" }}>
              Export recipe…
            </Button>
          )}
          <Button variant="contained" disabled={!ok || busy} onClick={() => void commit()} sx={{ textTransform: "none", borderRadius: "10px" }}>
            Save
          </Button>
        </Box>
      }
    >
      {error && (
        <Typography role="alert" sx={{ color: "var(--oh-red)", mb: 2 }}>
          {error}
        </Typography>
      )}
      <Box sx={{ ...CARD_SX, mb: 3 }}>
        <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1 }}>Start from a description</Typography>
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mb: 1.25, lineHeight: 1.45 }}>
          Write a sentence. The model on this Mac drafts the form. Nothing is saved until you Save.
        </Typography>
        <InputBase
          id="recipe-from-description"
          value={fromText}
          onChange={(e) => setFromText(e.target.value)}
          placeholder="A quiet recipe for packing a weekend bag."
          multiline
          minRows={2}
          inputProps={{ "aria-label": "Recipe description" }}
          sx={fieldSx}
        />
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 1.25, flexWrap: "wrap" }}>
          <Button onClick={() => void runDraft()} disabled={drafting || !fromText.trim()} sx={{ textTransform: "none" }}>
            {drafting ? "Drafting…" : "Draft this recipe"}
          </Button>
          {!modelReady && (
            <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)" }}>No model is running. Start one, then try again.</Typography>
          )}
        </Box>
        {draftNote && (
          <Typography role="status" sx={{ mt: 1, fontSize: 13.5, color: "var(--oh-label-2)" }}>
            {draftNote}
          </Typography>
        )}
      </Box>

      <Box
        sx={{
          display: "grid",
          gridTemplateColumns: { xs: "1fr", md: "minmax(0, 1.15fr) minmax(280px, 0.85fr)" },
          gap: 3,
          alignItems: "start",
        }}
      >
        <Box>
          <Box sx={{ mb: 2 }}>
            <Label htmlFor="recipe-name">Name</Label>
            <InputBase id="recipe-name" value={doc.name} onChange={(e) => patch({ name: e.target.value })} sx={fieldSx} />
            <FieldIssue issues={issues} field="name" show={showIssues} />
          </Box>

          <Box sx={{ mb: 2 }}>
            <Typography sx={{ fontSize: 13.5, fontWeight: 600, mb: 0.6 }}>Icon</Typography>
            <Box
              sx={{ display: "flex", flexWrap: "wrap", gap: 0.75 }}
              role="radiogroup"
              aria-label="Recipe icon"
              onKeyDown={(event) => {
                const keys = ["ArrowRight", "ArrowDown", "ArrowLeft", "ArrowUp"];
                if (!keys.includes(event.key)) return;
                event.preventDefault();
                const current = Math.max(0, RECIPE_ICONS.findIndex((item) => item.id === doc.icon));
                const delta = event.key === "ArrowRight" || event.key === "ArrowDown" ? 1 : -1;
                const next = (current + delta + RECIPE_ICONS.length) % RECIPE_ICONS.length;
                patch({ icon: RECIPE_ICONS[next].id });
                const group = event.currentTarget;
                window.requestAnimationFrame(() => {
                  (group.querySelector(`[data-icon="${RECIPE_ICONS[next].id}"]`) as HTMLElement | null)?.focus();
                });
              }}
            >
              {RECIPE_ICONS.map((item) => {
                const Mark = recipeIcon(item.id);
                const on = doc.icon === item.id;
                return (
                  <Button
                    key={item.id}
                    role="radio"
                    data-icon={item.id}
                    tabIndex={on ? 0 : -1}
                    aria-checked={on}
                    aria-label={item.label}
                    onClick={() => patch({ icon: item.id })}
                    sx={{
                      textTransform: "none",
                      borderRadius: "10px",
                      bgcolor: on ? "var(--oh-accent-soft)" : "var(--oh-fill)",
                      color: "var(--oh-label)",
                      gap: 0.75,
                    }}
                  >
                    <Mark sx={{ fontSize: 18 }} />
                    {item.label}
                  </Button>
                );
              })}
            </Box>
          </Box>

          <Box sx={{ mb: 2 }}>
            <Label htmlFor="recipe-summary">One-line promise</Label>
            <InputBase id="recipe-summary" value={doc.summary} onChange={(e) => patch({ summary: e.target.value })} sx={fieldSx} />
          </Box>
          <Box sx={{ mb: 2 }}>
            <Label htmlFor="recipe-duration">How long it takes</Label>
            <InputBase id="recipe-duration" value={doc.duration} onChange={(e) => patch({ duration: e.target.value })} placeholder="A short sitting" sx={fieldSx} />
          </Box>
          <Box sx={{ mb: 2.5 }}>
            <Label htmlFor="recipe-outcome">What you will have at the end</Label>
            <InputBase id="recipe-outcome" value={doc.outcome} onChange={(e) => patch({ outcome: e.target.value })} multiline minRows={2} sx={fieldSx} />
          </Box>

          <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1.25 }}>Ways to begin</Typography>
          {doc.starters.map((starter, index) => (
            <Box key={`${starter.id}-${index}`} sx={{ ...CARD_SX, mb: 1.25 }}>
              <Label htmlFor={`starter-label-${index}`}>Starter name</Label>
              <InputBase
                id={`starter-label-${index}`}
                value={starter.label}
                onChange={(e) =>
                  patch({
                    starters: doc.starters.map((item, i) => (i === index ? { ...item, label: e.target.value, id: item.id || slugOf(e.target.value) } : item)),
                  })
                }
                sx={{ ...fieldSx, mb: 1.25 }}
              />
              <FieldIssue issues={issues} field={`starters.${index}.label`} show={showIssues} />
              <Label htmlFor={`starter-promise-${index}`}>Promise</Label>
              <InputBase
                id={`starter-promise-${index}`}
                value={starter.promise}
                onChange={(e) => patch({ starters: doc.starters.map((item, i) => (i === index ? { ...item, promise: e.target.value } : item)) })}
                sx={{ ...fieldSx, mb: 1.25 }}
              />
              <Label htmlFor={`starter-message-${index}`}>Opening line</Label>
              <InputBase
                id={`starter-message-${index}`}
                value={starter.message}
                onChange={(e) => patch({ starters: doc.starters.map((item, i) => (i === index ? { ...item, message: e.target.value } : item)) })}
                sx={fieldSx}
              />
              {starter.fields.map((field, fieldIndex) => (
                <Box key={`${field.key}-${fieldIndex}`} sx={{ mt: 1.25 }}>
                  <Label htmlFor={`starter-field-${index}-${fieldIndex}`}>Question</Label>
                  <InputBase
                    id={`starter-field-${index}-${fieldIndex}`}
                    value={field.label}
                    onChange={(e) =>
                      patch({
                        starters: doc.starters.map((item, i) =>
                          i === index
                            ? {
                                ...item,
                                fields: item.fields.map((f, fi) =>
                                  fi === fieldIndex ? { ...f, label: e.target.value, key: f.key || stageIdOf(e.target.value) } : f,
                                ),
                              }
                            : item,
                        ),
                      })
                    }
                    sx={fieldSx}
                  />
                  <FieldIssue issues={issues} field={`starters.${index}.fields.${fieldIndex}`} show={showIssues} />
                </Box>
              ))}
              <Box sx={{ display: "flex", gap: 1, mt: 1.25, flexWrap: "wrap" }}>
                <Button
                  onClick={() =>
                    patch({
                      starters: doc.starters.map((item, i) => (i === index ? { ...item, fields: [...item.fields, emptyStarterField()] } : item)),
                    })
                  }
                  sx={{ textTransform: "none" }}
                >
                  Add a question
                </Button>
                {doc.starters.length > 1 && (
                  <Button onClick={() => patch({ starters: doc.starters.filter((_, i) => i !== index) })} sx={{ textTransform: "none" }}>
                    Remove
                  </Button>
                )}
              </Box>
            </Box>
          ))}
          <Button
            onClick={() =>
              patch({
                starters: [
                  ...doc.starters,
                  { id: `start-${doc.starters.length + 1}`, label: "Another way", promise: "", params: {}, fields: [], message: "Let's begin." } satisfies RecipeStarter,
                ],
              })
            }
            sx={{ textTransform: "none", mb: 3 }}
          >
            Add a way to begin
          </Button>

          <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1.25 }}>Stages</Typography>
          {undo && (
            <Box sx={{ ...CARD_SX, mb: 1.5, display: "flex", alignItems: "center", gap: 1 }} role="status">
              <Typography sx={{ flex: 1, fontSize: 14.5 }}>Stage removed.</Typography>
              <Button
                onClick={() => {
                  setDoc((current) => ({ ...current, stages: undo.stages }));
                  setStageIndex(undo.index);
                  setUndo(null);
                  focusStage(undo.index);
                }}
                sx={{ textTransform: "none" }}
              >
                Undo
              </Button>
            </Box>
          )}
          <FieldIssue issues={issues} field="stages" show={showIssues} />
          <Box role="listbox" aria-label="Stages" sx={{ display: "flex", flexDirection: "column", gap: 0.75, mb: 1.5 }}>
            {doc.stages.map((item, index) => {
              const selected = index === stageIndex;
              return (
                <Box
                  key={`${item.id}-${index}`}
                  ref={(node: HTMLElement | null) => {
                    stageNodes.current[index] = node;
                  }}
                  role="option"
                  aria-selected={selected}
                  tabIndex={0}
                  draggable
                  onDragStart={() => {
                    dragFrom.current = index;
                  }}
                  onDragOver={(e) => e.preventDefault()}
                  onDrop={() => {
                    const from = dragFrom.current;
                    dragFrom.current = null;
                    if (from == null) return;
                    setDoc((current) => ({ ...current, stages: moveStage(current.stages, from, index) }));
                    setStageIndex(index);
                    focusStage(index);
                  }}
                  onClick={() => setStageIndex(index)}
                  onKeyDown={(e) => onStageKey(e, index)}
                  sx={{
                    ...CARD_SX,
                    display: "flex",
                    alignItems: "center",
                    gap: 1,
                    cursor: "pointer",
                    outline: selected ? "2px solid var(--oh-accent)" : "none",
                    "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                  }}
                >
                  <IconButton aria-label={`Reorder ${item.label || "stage"}`} size="small" sx={{ cursor: "grab" }}>
                    <DragIndicatorIcon fontSize="small" />
                  </IconButton>
                  <Box sx={{ flex: 1, minWidth: 0 }}>
                    <Typography sx={{ fontWeight: 650 }}>{item.label || "Untitled stage"}</Typography>
                    <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>{item.summary || "One sentence for the overview."}</Typography>
                  </Box>
                  <Button
                    aria-label={`Move ${item.label || "stage"} up`}
                    disabled={index === 0}
                    onClick={(e) => {
                      e.stopPropagation();
                      setDoc((current) => ({ ...current, stages: moveStage(current.stages, index, index - 1) }));
                      setStageIndex(index - 1);
                      focusStage(index - 1);
                    }}
                    sx={{ textTransform: "none", minWidth: 0 }}
                  >
                    Up
                  </Button>
                  <Button
                    aria-label={`Move ${item.label || "stage"} down`}
                    disabled={index === doc.stages.length - 1}
                    onClick={(e) => {
                      e.stopPropagation();
                      setDoc((current) => ({ ...current, stages: moveStage(current.stages, index, index + 1) }));
                      setStageIndex(index + 1);
                      focusStage(index + 1);
                    }}
                    sx={{ textTransform: "none", minWidth: 0 }}
                  >
                    Down
                  </Button>
                  <Button
                    aria-label={`Delete ${item.label || "stage"}`}
                    disabled={doc.stages.length <= 1}
                    onClick={(e) => {
                      e.stopPropagation();
                      deleteStage(index);
                    }}
                    sx={{ textTransform: "none", minWidth: 0, color: "var(--oh-red)" }}
                  >
                    Delete
                  </Button>
                </Box>
              );
            })}
          </Box>
          <Button
            onClick={() => {
              setDoc((current) => ({ ...current, stages: addStage(current.stages) }));
              setStageIndex(doc.stages.length);
            }}
            sx={{ textTransform: "none", mb: 2 }}
          >
            Add a stage
          </Button>

          {stage && (
            <Box sx={{ ...CARD_SX, mb: 2 }}>
              <Label htmlFor="stage-label">Stage name</Label>
              <InputBase
                id="stage-label"
                value={stage.label}
                onChange={(e) => patchStage(stageIndex, { label: e.target.value, id: stage.id || stageIdOf(e.target.value) })}
                sx={{ ...fieldSx, mb: 1.25 }}
              />
              <FieldIssue issues={issues} field={`stages.${stageIndex}.label`} show={showIssues} />
              <Label htmlFor="stage-summary">One sentence for the overview</Label>
              <InputBase id="stage-summary" value={stage.summary} onChange={(e) => patchStage(stageIndex, { summary: e.target.value })} sx={{ ...fieldSx, mb: 1.25 }} />
              <Label htmlFor="stage-needs">What this stage needs</Label>
              <InputBase id="stage-needs" value={stage.needs} onChange={(e) => patchStage(stageIndex, { needs: e.target.value })} multiline minRows={2} sx={{ ...fieldSx, mb: 1.25 }} />
              <Label htmlFor="stage-action">Action</Label>
              <InputBase
                id="stage-action"
                value={stage.action?.label ?? ""}
                onChange={(e) => patchStage(stageIndex, { action: { label: e.target.value, kind: stage.action?.kind || "focus" } })}
                sx={{ ...fieldSx, mb: 1.25 }}
              />
              <Label htmlFor="stage-chips">Chips, one per line</Label>
              <InputBase
                id="stage-chips"
                value={stage.chips.join("\n")}
                onChange={(e) => patchStage(stageIndex, { chips: e.target.value.split("\n").map((line) => line.trim()).filter(Boolean) })}
                multiline
                minRows={2}
                sx={{ ...fieldSx, mb: 1.25 }}
              />
              <Label htmlFor="stage-instructions">Instructions</Label>
              <InputBase
                id="stage-instructions"
                value={stage.instructions}
                onChange={(e) => patchStage(stageIndex, { instructions: e.target.value })}
                multiline
                minRows={5}
                sx={fieldSx}
              />
              <FieldIssue issues={issues} field={`stages.${stageIndex}.instructions`} show={showIssues} />
              <FieldIssue issues={issues} field={`stages.${stageIndex}.inputArtifacts`} show={showIssues} />
            </Box>
          )}

          <Button onClick={() => setMore((v) => !v)} aria-expanded={more} sx={{ textTransform: "none", px: 0, mb: more ? 1.5 : 0 }}>
            {more ? "Hide more settings" : "More settings"}
          </Button>
          {more && (
            <Box sx={{ ...CARD_SX }}>
              <Label htmlFor="recipe-description">Longer description</Label>
              <InputBase id="recipe-description" value={doc.description} onChange={(e) => patch({ description: e.target.value })} multiline minRows={2} sx={{ ...fieldSx, mb: 1.25 }} />
              <Label htmlFor="recipe-prompt">Standing instructions</Label>
              <InputBase id="recipe-prompt" value={doc.systemPrompt} onChange={(e) => patch({ systemPrompt: e.target.value })} multiline minRows={4} sx={{ ...fieldSx, mb: 1.25 }} />
              <Label htmlFor="recipe-tools">Tools, one per line</Label>
              <InputBase
                id="recipe-tools"
                value={doc.toolsAllow.join("\n")}
                onChange={(e) => patch({ toolsAllow: e.target.value.split("\n").map((line) => line.trim()).filter(Boolean) })}
                multiline
                minRows={3}
                sx={{ ...fieldSx, mb: 1.25 }}
              />
              <FieldIssue issues={issues} field="tools" show={showIssues} />
              {stage && (
                <>
                  <Label htmlFor="stage-id">Stage id</Label>
                  <InputBase id="stage-id" value={stage.id} onChange={(e) => patchStage(stageIndex, { id: e.target.value })} sx={{ ...fieldSx, mb: 1.25 }} />
                  <Label htmlFor="stage-output">Result name</Label>
                  <InputBase
                    id="stage-output"
                    value={stage.outputArtifact}
                    onChange={(e) => patchStage(stageIndex, { outputArtifact: e.target.value })}
                    sx={{ ...fieldSx, mb: 1.25 }}
                  />
                  <Button
                    aria-pressed={stage.approvalGate}
                    onClick={() => patchStage(stageIndex, { approvalGate: !stage.approvalGate })}
                    sx={{ textTransform: "none", mb: 1.25 }}
                  >
                    {stage.approvalGate ? "This stage waits for approval" : "This stage does not wait for approval"}
                  </Button>
                </>
              )}
              <Typography sx={{ fontSize: 13.5, fontWeight: 600, mb: 0.6 }}>Privacy</Typography>
              <Box sx={{ display: "flex", flexWrap: "wrap", gap: 0.75 }}>
                {(
                  [
                    ["localOnly", "Stays on this Mac"],
                    ["allowWeb", "Allow web"],
                    ["allowShell", "Allow shell"],
                    ["excludeSleep", "Leave Sleep out"],
                    ["excludeGlobalMemory", "Leave global memory out"],
                  ] as const
                ).map(([key, label]) => {
                  const on = !!doc.privacy[key];
                  return (
                    <Button
                      key={key}
                      aria-pressed={on}
                      onClick={() => patch({ privacy: { ...doc.privacy, [key]: !on } })}
                      sx={{
                        textTransform: "none",
                        borderRadius: "999px",
                        bgcolor: on ? "var(--oh-accent)" : "var(--oh-fill-2)",
                        color: on ? "var(--oh-on-accent)" : "var(--oh-label)",
                      }}
                    >
                      {label}
                    </Button>
                  );
                })}
              </Box>
              <FieldIssue issues={issues} field="privacy" show={showIssues} />
            </Box>
          )}
        </Box>

        <Box sx={{ position: { md: "sticky" }, top: { md: 16 } }} aria-label="Live preview">
          <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1.25 }}>Gallery card</Typography>
          <Box sx={{ ...CARD_SX, display: "flex", flexDirection: "column", gap: 1.1, mb: 2.5, minHeight: 168 }}>
            <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
              <Box
                aria-hidden
                sx={{
                  width: 36,
                  height: 36,
                  borderRadius: "10px",
                  bgcolor: "var(--oh-accent-soft)",
                  color: "var(--oh-accent)",
                  display: "grid",
                  placeItems: "center",
                }}
              >
                <Icon sx={{ fontSize: 20 }} />
              </Box>
              <Box>
                <Typography sx={{ fontSize: 18, fontWeight: 650, letterSpacing: "-0.02em" }}>{preview.name}</Typography>
                <Typography sx={{ fontSize: 12.5, color: "var(--oh-label-3)" }}>{recipeOrigin(preview)}</Typography>
              </Box>
              {preview.privacy.localOnly && <LockIcon sx={{ fontSize: 16, color: "var(--oh-label-3)", ml: "auto" }} titleAccess="Stays on this Mac" />}
            </Box>
            <Typography sx={{ fontSize: 14.5, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{recipeSummary(preview)}</Typography>
            <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)" }}>{recipeDuration(preview)}</Typography>
            <RecipeStageProgress stages={recipeStages(preview)} label={`${preview.name} stages`} />
          </Box>

          <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 1.25 }}>Overview</Typography>
          <Box sx={{ ...CARD_SX }}>
            <Typography sx={{ fontSize: 16, mb: 0.5 }}>{recipeOutcome(preview)}</Typography>
            <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)", mb: 1.5 }}>{recipeDuration(preview)}</Typography>
            <Box component="ol" aria-label="Preview stages" sx={{ m: 0, p: 0, listStyle: "none", mb: 1.5 }}>
              {recipeStages(preview).map((item) => (
                <Box component="li" key={item.id} sx={{ mb: 1 }}>
                  <Typography sx={{ fontSize: 15, fontWeight: 650 }}>{item.label}</Typography>
                  <Typography sx={{ fontSize: 13.5, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{item.summary}</Typography>
                </Box>
              ))}
            </Box>
            <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)", mb: 0.75 }}>Ways to begin</Typography>
            {recipeStarters(preview).map((item) => (
              <Typography key={item.id} sx={{ fontSize: 14, mb: 0.5 }}>
                {item.label}
              </Typography>
            ))}
          </Box>
        </Box>
      </Box>

      <Dialog open={leaving} onClose={() => setLeaving(false)}>
        <DialogTitle>Leave without saving?</DialogTitle>
        <DialogContent>
          <Typography sx={{ color: "var(--oh-label-2)" }}>Your draft stays on this Mac. The recipe folder is unchanged until you Save.</Typography>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setLeaving(false)} sx={{ textTransform: "none" }}>
            Keep editing
          </Button>
          <Button
            onClick={() => {
              setLeaving(false);
              onCancel();
            }}
            sx={{ textTransform: "none" }}
          >
            Leave
          </Button>
        </DialogActions>
      </Dialog>
    </Page>
  );
}

export function filledPreviewDocument(): RecipeDocument {
  const doc = blankDocument();
  doc.name = "Garden notes";
  doc.icon = "notes";
  doc.summary = "Keep a quiet log of the garden.";
  doc.duration = "A short sitting";
  doc.outcome = "A note of what changed and what to do next.";
  doc.stages = [
    {
      ...blankDocument().stages[0],
      id: "notice",
      label: "Notice",
      summary: "Say what you saw today.",
      needs: "Tell me what changed in the garden.",
      skill: "notice",
      outputArtifact: "GardenNotice",
    },
    {
      ...blankDocument().stages[0],
      id: "next",
      label: "Next",
      summary: "Choose one thing to do next.",
      needs: "Pick one next step.",
      skill: "next",
      inputArtifacts: ["GardenNotice"],
      outputArtifact: "GardenNext",
      approvalGate: true,
    },
  ];
  return doc;
}
