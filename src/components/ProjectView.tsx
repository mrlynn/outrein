import { useEffect, useRef, useState } from "react";
import {
  Box,
  Button,
  CircularProgress,
  IconButton,
  InputBase,
  Menu,
  MenuItem,
  TextField,
  Tooltip,
  Typography,
} from "@mui/material";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import MoreIcon from "@mui/icons-material/MoreHoriz";
import AddIcon from "@mui/icons-material/AddRounded";
import ChatIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import AttachIcon from "@mui/icons-material/AttachFileRounded";
import { modelName, type Attachment, type Conversation, type ModelEntry, type Project, type ProjectDraft } from "../api";
import { addFiles, droppedFiles, estimateTokens, formatTokens, type ReadFile } from "../ui/files";
import { FileChip } from "./FileChip";
import { formatWhen } from "../ui/format";
import { ProjectWiki } from "./ProjectWiki";
import { ContextMeter } from "./ContextMeter";
import type { ContextReport, ProjectUsage } from "../api";
import type { WikiInfo } from "../api";
import { useRunMarks } from "../runState";

/** Project files share this many tokens of every chat's prompt (projects.rs FILES_BUDGET / 4). */
export const FILES_TOKEN_BUDGET = 15_000;
const MAX_PROJECT_FILES = 20;

interface Props {
  project: Project;
  chats: Conversation[];
  models: ModelEntry[];
  onSave: (draft: ProjectDraft) => Promise<void>;
  /** Asks to delete the project; the caller confirms. */
  onDelete: () => void;
  onNewChat: () => void;
  onOpenChat: (id: string) => void;
  /** Opens a folder picker; null when the person cancels. */
  onChooseFolder: () => Promise<string | null>;
  readFile?: ReadFile;
  /** Opens a new chat in the project with this message ready to send. */
  onStartChat?: (prompt: string) => void;
  /** A fixed wiki for the preview and tests. */
  wikiFixture?: WikiInfo;
  wikiFixturePage?: string;
  /** The model a new chat uses when the project has none. */
  currentModel?: string | null;
  /** A fixed context meter for the preview and tests. */
  contextFixture?: { report: ContextReport; usage: ProjectUsage };
}

export function draftOf(p: Project): ProjectDraft {
  return { name: p.name, instructions: p.instructions, workspace: p.workspace, model: p.model, files: p.files };
}

function Card({ title, hint, children, action }: { title: string; hint?: string; children: React.ReactNode; action?: React.ReactNode }) {
  return (
    <Box
      component="section"
      aria-label={title}
      sx={{ p: 1.75, borderRadius: "12px", border: "0.5px solid var(--oh-separator)", bgcolor: "var(--oh-content)" }}
    >
      <Box sx={{ display: "flex", alignItems: "center", mb: hint ? 0.25 : 1 }}>
        <Typography component="h2" sx={{ flex: 1, fontSize: 13, fontWeight: 650 }}>
          {title}
        </Typography>
        {action}
      </Box>
      {hint && <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mb: 1, lineHeight: 1.45 }}>{hint}</Typography>}
      {children}
    </Box>
  );
}

/** A project's page: start a chat, see its chats, and edit what every chat shares. */
export function ProjectView({ project, chats, models, onSave, onDelete, onNewChat, onOpenChat, onChooseFolder, readFile, onStartChat, wikiFixture, wikiFixturePage, currentModel, contextFixture }: Props) {
  const [name, setName] = useState(project.name);
  const [instructions, setInstructions] = useState(project.instructions);
  const [saved, setSaved] = useState<"idle" | "saving" | "saved">("idle");
  const [error, setError] = useState<string | null>(null);
  const [menu, setMenu] = useState<HTMLElement | null>(null);
  const marks = useRunMarks();
  const [dragging, setDragging] = useState(false);
  const fileInput = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setName(project.name);
    setInstructions(project.instructions);
    setError(null);
  }, [project.id, project.name, project.instructions]);

  const save = async (patch: Partial<ProjectDraft>) => {
    setSaved("saving");
    setError(null);
    try {
      await onSave({ ...draftOf(project), ...patch });
      setSaved("saved");
    } catch (e) {
      setError(String(e).replace(/^Error: /, ""));
      setSaved("idle");
    }
  };

  const add = async (list: File[]) => {
    if (!list.length) return;
    const { files, problems } = await addFiles(project.files, list, readFile);
    const kept = files.slice(0, MAX_PROJECT_FILES);
    if (kept.length !== project.files.length) await save({ files: kept });
    if (problems.length || files.length > MAX_PROJECT_FILES) {
      setError([...problems, ...(files.length > MAX_PROJECT_FILES ? [`A project can hold up to ${MAX_PROJECT_FILES} files.`] : [])].join(" "));
    }
  };

  const removeFile = (f: Attachment) => void save({ files: project.files.filter((x) => x !== f) });

  const tokens = project.files.reduce((n, f) => n + estimateTokens(f.text), 0);
  const over = tokens > FILES_TOKEN_BUDGET;
  const modelLabel = (key: string) => models.find((m) => m.key === key)?.name ?? modelName(key);

  return (
    <Box sx={{ flex: 1, overflowY: "auto" }}>
      <Box sx={{ maxWidth: 980, mx: "auto", px: 4, py: 5 }}>
        <Box sx={{ display: "flex", alignItems: "center", gap: 1, mb: 0.5 }}>
          <FolderIcon sx={{ fontSize: 26, color: "var(--oh-accent)" }} />
          <InputBase
            value={name}
            onChange={(e) => setName(e.target.value)}
            onBlur={() => name.trim() && name.trim() !== project.name && void save({ name: name.trim() })}
            onKeyDown={(e) => {
              if (e.key === "Enter") (e.target as HTMLInputElement).blur();
              if (e.key === "Escape") setName(project.name);
            }}
            inputProps={{ "aria-label": "Project name" }}
            sx={{ flex: 1, fontSize: 26, fontWeight: 700, letterSpacing: "-0.01em" }}
          />
          <Typography aria-live="polite" sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>
            {saved === "saving" ? "Saving…" : saved === "saved" ? "Saved" : ""}
          </Typography>
          <IconButton aria-label="Project actions" onClick={(e) => setMenu(e.currentTarget)}>
            <MoreIcon />
          </IconButton>
          <Menu anchorEl={menu} open={!!menu} onClose={() => setMenu(null)}>
            <MenuItem
              onClick={() => {
                setMenu(null);
                onDelete();
              }}
              sx={{ color: "var(--oh-red)" }}
            >
              Delete Project…
            </MenuItem>
          </Menu>
        </Box>
        {error && (
          <Typography role="alert" sx={{ fontSize: 12, color: "var(--oh-red)", mb: 1 }}>
            {error}
          </Typography>
        )}

        <Box sx={{ display: "grid", gridTemplateColumns: { xs: "1fr", md: "minmax(0, 1fr) 320px" }, gap: 3, mt: 2.5 }}>
          <Box>
            <Box
              component="button"
              type="button"
              onClick={onNewChat}
              sx={{
                width: "100%",
                display: "flex",
                alignItems: "center",
                gap: 1.25,
                px: 2,
                height: 52,
                borderRadius: "12px",
                border: "1px solid var(--oh-separator)",
                bgcolor: "var(--oh-content)",
                color: "var(--oh-label-3)",
                font: "inherit",
                fontSize: 15,
                textAlign: "left",
                cursor: "text",
                boxShadow: "0 1px 3px rgba(0,0,0,0.05)",
                "&:hover": { borderColor: "var(--oh-accent)" },
                "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
              }}
            >
              <AddIcon sx={{ color: "var(--oh-accent)" }} />
              <Box component="span" sx={{ flex: 1 }}>
                New chat in {project.name}
              </Box>
            </Box>

            <Typography component="h2" sx={{ mt: 3, mb: 1, fontSize: 13, fontWeight: 650, color: "var(--oh-label-2)" }}>
              Chats
            </Typography>
            {chats.length === 0 ? (
              <Typography sx={{ fontSize: 13, color: "var(--oh-label-3)", lineHeight: 1.5 }}>
                No chats yet. Chats you start here share this project's instructions, files and folder. You can also
                move a chat in from its menu in the sidebar.
              </Typography>
            ) : (
              <Box component="nav" aria-label={`Chats in ${project.name}`} sx={{ display: "flex", flexDirection: "column" }}>
                {chats.map((c) => (
                  <Box
                    key={c.id}
                    component="button"
                    type="button"
                    onClick={() => onOpenChat(c.id)}
                    sx={{
                      display: "flex",
                      alignItems: "center",
                      gap: 1.25,
                      px: 1.25,
                      py: 1.1,
                      border: 0,
                      borderBottom: "0.5px solid var(--oh-separator)",
                      bgcolor: "transparent",
                      color: "var(--oh-label)",
                      font: "inherit",
                      textAlign: "left",
                      cursor: "pointer",
                      "&:hover": { bgcolor: "var(--oh-fill)" },
                      "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
                    }}
                  >
                    <ChatIcon sx={{ fontSize: 16, color: "var(--oh-label-3)" }} />
                    <Box component="span" sx={{ flex: 1, minWidth: 0, fontSize: 13.5, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {c.title}
                    </Box>
                    {marks.running.has(c.id) ? (
                      <Box component="span" sx={{ display: "flex", alignItems: "center", gap: 0.75, fontSize: 12, color: "var(--oh-label-2)", flexShrink: 0 }}>
                        <CircularProgress size={11} thickness={6} aria-hidden sx={{ color: "var(--oh-label-2)" }} />
                        Working…
                      </Box>
                    ) : marks.unseen.has(c.id) ? (
                      <Box component="span" sx={{ display: "flex", alignItems: "center", gap: 0.75, fontSize: 12, color: "var(--oh-accent)", flexShrink: 0 }}>
                        <Box component="span" aria-hidden sx={{ width: 8, height: 8, borderRadius: "50%", bgcolor: "var(--oh-accent)" }} />
                        New reply
                      </Box>
                    ) : (
                      <Box component="span" sx={{ fontSize: 12, color: "var(--oh-label-3)", flexShrink: 0 }}>
                        {formatWhen(c.updatedAt)}
                      </Box>
                    )}
                  </Box>
                ))}
              </Box>
            )}
          </Box>

          <Box sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
            <Card title="Instructions" hint="Every chat in the project reads these first.">
              <InputBase
                multiline
                minRows={4}
                maxRows={14}
                value={instructions}
                onChange={(e) => setInstructions(e.target.value)}
                onBlur={() => instructions !== project.instructions && void save({ instructions })}
                placeholder="For example: The site uses Next.js and MUI. Keep answers short and show code as diffs."
                inputProps={{ "aria-label": "Project instructions" }}
                sx={{
                  width: "100%",
                  fontSize: 13,
                  lineHeight: 1.5,
                  p: 1,
                  borderRadius: "8px",
                  bgcolor: "var(--oh-fill)",
                  "& textarea::placeholder": { color: "var(--oh-label-3)", opacity: 1 },
                }}
              />
            </Card>

            <ProjectWiki projectId={project.id} onStartChat={onStartChat} fixture={wikiFixture} fixturePage={wikiFixturePage} readFile={readFile} />

            <Card
              title="Files"
              hint="Reference material every chat can read, such as specs, notes or style guides."
              action={
                <Tooltip title="Add files">
                  <IconButton size="small" aria-label="Add files" onClick={() => fileInput.current?.click()}>
                    <AttachIcon fontSize="small" />
                  </IconButton>
                </Tooltip>
              }
            >
              <Box
                onDragOver={(e) => {
                  e.preventDefault();
                  setDragging(true);
                }}
                onDragLeave={() => setDragging(false)}
                onDrop={(e) => {
                  e.preventDefault();
                  setDragging(false);
                  void add(droppedFiles(e.dataTransfer));
                }}
                sx={{
                  minHeight: 44,
                  p: project.files.length ? 0 : 1,
                  borderRadius: "8px",
                  border: dragging ? "1.5px dashed var(--oh-accent)" : project.files.length ? "none" : "1px dashed var(--oh-separator)",
                  display: "flex",
                  flexWrap: "wrap",
                  gap: 0.75,
                  alignItems: "center",
                  justifyContent: project.files.length ? "flex-start" : "center",
                }}
              >
                {project.files.length === 0 ? (
                  <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>Drop PDFs, text or code here</Typography>
                ) : (
                  project.files.map((f, i) => <FileChip key={`${f.name}-${i}`} file={f} onRemove={() => removeFile(f)} />)
                )}
              </Box>
              {project.files.length > 0 && (
                <Typography sx={{ mt: 1, fontSize: 11.5, color: over ? "var(--oh-orange)" : "var(--oh-label-3)" }}>
                  About {formatTokens(tokens)}
                  {over ? ` of ${formatTokens(FILES_TOKEN_BUDGET)} at most. Files past this model's share are named but not sent; see Context.` : ". Small windows send less; see Context."}
                </Typography>
              )}
              <input
                ref={fileInput}
                type="file"
                multiple
                hidden
                aria-hidden
                onChange={(e) => {
                  void add(Array.from(e.target.files ?? []));
                  e.target.value = "";
                }}
              />
            </Card>

            <ContextMeter projectId={project.id} model={project.model ?? currentModel ?? null} version={project.updatedAt} fixture={contextFixture} />

            <Card title="Folder" hint="New chats in the project work here.">
              <Box sx={{ display: "flex", alignItems: "center", gap: 1 }}>
                <Typography
                  noWrap
                  title={project.workspace ?? undefined}
                  sx={{ flex: 1, minWidth: 0, fontSize: 12.5, fontFamily: project.workspace ? "var(--oh-mono)" : "inherit", color: project.workspace ? "var(--oh-label)" : "var(--oh-label-3)", direction: project.workspace ? "rtl" : "ltr", textAlign: "left" }}
                >
                  {project.workspace ? <bdi>{project.workspace}</bdi> : "None. Each chat gets its own scratch folder."}
                </Typography>
                <Button
                  size="small"
                  onClick={async () => {
                    const picked = await onChooseFolder();
                    if (picked) await save({ workspace: picked });
                  }}
                >
                  {project.workspace ? "Change…" : "Choose…"}
                </Button>
                {project.workspace && (
                  <Button size="small" color="inherit" onClick={() => void save({ workspace: null })}>
                    Clear
                  </Button>
                )}
              </Box>
            </Card>

            <Card title="Model" hint="New chats in the project start with this model.">
              <TextField
                select
                size="small"
                fullWidth
                value={project.model ?? ""}
                onChange={(e) => void save({ model: e.target.value || null })}
                slotProps={{ select: { displayEmpty: true, inputProps: { "aria-label": "Project model" } } }}
              >
                <MenuItem value="">The model you last used</MenuItem>
                {project.model && !models.some((m) => m.key === project.model) && <MenuItem value={project.model}>{modelLabel(project.model)} (not installed)</MenuItem>}
                {models.map((m) => (
                  <MenuItem key={m.key} value={m.key}>
                    {m.name}
                  </MenuItem>
                ))}
              </TextField>
            </Card>
          </Box>
        </Box>
      </Box>

    </Box>
  );
}
