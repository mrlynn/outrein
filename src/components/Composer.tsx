import { useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, type ReactNode, type Ref, type RefObject } from "react";
import { Box, IconButton, InputBase, Popover, Tooltip, Typography } from "@mui/material";
import ArrowUpIcon from "@mui/icons-material/ArrowUpwardRounded";
import StopIcon from "@mui/icons-material/StopRounded";
import ImageIcon from "@mui/icons-material/ImageOutlined";
import AttachIcon from "@mui/icons-material/AddRounded";
import ExpandIcon from "@mui/icons-material/ExpandMoreRounded";
import UploadIcon from "@mui/icons-material/FileUploadOutlined";
import CloseIcon from "@mui/icons-material/CloseRounded";
import SuggestIcon from "@mui/icons-material/AutoAwesomeOutlined";
import { addImages, imageFiles, IMAGE_TYPES, MAX_IMAGES } from "../ui/images";
import type { Attachment, Profile, Vision } from "../api";
import { AssistantBird } from "../art/AssistantBird";
import { addressed, dropToken, keepMentioned, type MentionSource } from "../ui/mentions";
import { addFiles, droppedFiles, isImage, MAX_FILES, type ReadFile } from "../ui/files";
import { dictation, placeWords, useDictation } from "../ui/dictation";
import { speaker } from "../ui/speak";
import { DictationStrip, MicButton } from "./Dictation";
import { FileChip } from "./FileChip";
import { mentionAria, MentionMenu, MentionText, useMentions } from "./MentionMenu";

/** A skill offered as a slash command in the composer. */
export interface SlashCommand {
  name: string;
  description: string;
  source: string;
}

/** Commands that match what is typed, while the text is still a bare `/word`. */
export function slashMatches(value: string, commands: SlashCommand[]): SlashCommand[] {
  const match = /^\/([a-z0-9_-]*)$/i.exec(value);
  if (!match) return [];
  const typed = match[1].toLowerCase();
  const starts = commands.filter((c) => c.name.startsWith(typed));
  const contains = commands.filter((c) => !c.name.startsWith(typed) && c.name.includes(typed));
  return [...starts, ...contains].slice(0, 8);
}

interface Props {
  value: string;
  onChange: (v: string) => void;
  onSend: () => void;
  onStop: () => void;
  busy: boolean;
  disabled?: boolean;
  placeholder: string;
  inputRef?: Ref<HTMLTextAreaElement>;
  /** Controls shown under the text: tools, workspace, profile. */
  accessories?: ReactNode;
  /** Attached images as data URLs. Leave out to turn image input off. */
  images?: string[];
  onImagesChange?: (images: string[]) => void;
  /** Shown above the field while images are attached, such as a warning that the model can't see. */
  imageNote?: ReactNode;
  /** Shown above the field: something to do with what is in it. */
  offer?: ReactNode;
  /** False blocks sending while images are attached. */
  imagesAllowed?: boolean;
  /** Attached PDFs, text and code files. Leave out to take images only. */
  files?: Attachment[];
  onFilesChange?: (files: Attachment[]) => void;
  /** Reads a file. The app's reader by default; tests and the preview pass their own. */
  readFile?: ReadFile;
  /** Takes files dropped anywhere in the window, not only on the field. */
  dropAnywhere?: boolean;
  /** Skills that can be run by typing `/name`. */
  commands?: SlashCommand[];
  /** What typing `@` offers: assistants, files, folders and recipes. */
  mentions?: MentionSource;
  /** A next message offered when the last turn ended. Shown while the field is empty. */
  suggestion?: string | null;
  /** Why the suggestion was made: the model's read of the last answer. */
  suggestionNote?: string;
  /** True while the next-step hook is still writing a suggestion. */
  suggesting?: boolean;
  onAcceptSuggestion?: () => void;
  onDismissSuggestion?: () => void;
  /** The model menu button, shown after the attach button. */
  modelControl?: ReactNode;
  /** The chat this field writes to. Leave out for a field that takes no dictation. */
  origin?: string;
  /** Starts dictation, or finishes it, from the menu bar's shortcut. */
  dictateRef?: RefObject<(() => void) | null>;
  /** Starts a conversation with Pip. */
  onTalk?: () => void;
  /** "home" is the larger field in the middle of the new-chat screen. */
  variant?: "chat" | "home";
}

/** The floating message field at the bottom of a chat. */
export function Composer({
  value,
  onChange,
  onSend,
  onStop,
  busy,
  disabled,
  placeholder,
  inputRef,
  accessories,
  images,
  onImagesChange,
  imageNote,
  offer,
  imagesAllowed = true,
  files,
  onFilesChange,
  readFile,
  dropAnywhere = false,
  commands = [],
  mentions,
  suggestion,
  suggestionNote,
  suggesting,
  onAcceptSuggestion,
  onDismissSuggestion,
  modelControl,
  origin,
  dictateRef,
  onTalk,
  variant = "chat",
}: Props) {
  const home = variant === "home";
  const offering = !!suggestion && !value && !busy && !disabled;
  const [dragging, setDragging] = useState(false);
  const [highlight, setHighlight] = useState(0);
  const [dismissed, setDismissed] = useState<string | null>(null);
  const matches = dismissed === value ? [] : slashMatches(value, commands);
  const active = Math.min(highlight, Math.max(0, matches.length - 1));
  const complete = (command: SlashCommand) => {
    onChange(`/${command.name} `);
    setHighlight(0);
  };
  const [problem, setProblem] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const attached = images ?? [];
  const attachedFiles = files ?? [];
  const [reading, setReading] = useState<string[]>([]);
  const [windowDrag, setWindowDrag] = useState(false);
  const takesFiles = !!onFilesChange;
  const canAttach = (!!onImagesChange || takesFiles) && !disabled && !busy;
  // Dictated words go where the caret was when it began.
  const visited = useRef(false);
  const spot = useRef({ value: "", start: 0, end: 0 });
  const voice = useDictation(origin, (text) => {
    speaker.dictated(true);
    const el = field();
    const to = placeWords(value, text, spot.current);
    caretNext.current = to.start + to.insert.length;
    // The browser's own way of typing keeps it one step for ⌘Z.
    if (el && !el.disabled) {
      el.focus();
      el.setSelectionRange(to.start, to.end);
      if (document.execCommand?.("insertText", false, to.insert)) return;
    }
    write(value.slice(0, to.start) + to.insert + value.slice(to.end));
  });
  const dictate = () => {
    if (voice.active) {
      if (voice.now?.phase === "recording") dictation.done();
      return;
    }
    if (!voice.offered || disabled || busy) return;
    const el = field();
    // A field nobody has been in has its caret at 0, which means nothing.
    const [start, end] = el && visited.current ? [el.selectionStart, el.selectionEnd] : [value.length, value.length];
    spot.current = { value, start, end };
    voice.start();
  };
  useImperativeHandle(dictateRef, () => dictate);
  const canSend =
    !voice.active &&
    (!!value.trim() || attached.length > 0 || attachedFiles.length > 0) &&
    !disabled &&
    !busy &&
    reading.length === 0 &&
    (attached.length === 0 || imagesAllowed);

  // The latest lists, for reads that finish after another change.
  const latest = useRef({ attached, attachedFiles });
  latest.current = { attached, attachedFiles };

  const take = async (picked: File[]) => {
    if (!picked.length) return;
    const pictures = takesFiles ? picked.filter(isImage) : picked;
    const others = takesFiles ? picked.filter((f) => !isImage(f)) : [];
    const problems: string[] = [];
    if (pictures.length) {
      if (onImagesChange) {
        const out = await addImages(latest.current.attached, pictures);
        problems.push(...out.problems);
        if (out.images.length !== latest.current.attached.length) onImagesChange(out.images);
      } else {
        problems.push("This chat can't take images.");
      }
    }
    if (others.length && onFilesChange) {
      setReading((r) => [...r, ...others.map((f) => f.name)]);
      try {
        const out = await addFiles(latest.current.attachedFiles, others, readFile);
        problems.push(...out.problems);
        if (out.files.length !== latest.current.attachedFiles.length) onFilesChange(out.files);
      } finally {
        setReading((r) => r.filter((name) => !others.some((f) => f.name === name)));
      }
    }
    setProblem(problems[0] ?? null);
  };
  const rootRef = useRef<HTMLDivElement>(null);
  // `@` mentions. The caret decides which one is being typed.
  const [caret, setCaret] = useState(value.length);
  const [scrolled, setScrolled] = useState(0);
  const caretNext = useRef<number | null>(null);
  const field = () => rootRef.current?.querySelector("textarea") ?? null;
  useLayoutEffect(() => {
    if (caretNext.current === null) return;
    field()?.setSelectionRange(caretNext.current, caretNext.current);
    caretNext.current = null;
  }, [value]);
  const write = (text: string) => {
    if (!text) speaker.dictated(false);
    onChange(text);
    // Deleting a mention takes its file along.
    const kept = keepMentioned(text, latest.current.attachedFiles);
    if (kept !== latest.current.attachedFiles) onFilesChange?.(kept);
  };
  const mention = useMentions({
    value,
    caret,
    source: disabled ? undefined : mentions,
    files: () => latest.current.attachedFiles,
    onFiles: onFilesChange,
    onProblem: setProblem,
    onReading: (name, on) => setReading((r) => (on ? [...r, name] : r.filter((n) => n !== name))),
    onText: (text, at) => {
      caretNext.current = at;
      setCaret(at);
      onChange(text);
    },
  });
  const guest = mentions ? addressed(value, mentions.assistants, mentions.currentId) : undefined;
  const tokens = [
    ...attachedFiles.flatMap((f) => (f.mention ? [f.mention] : [])),
    ...(mentions?.chatFiles.map((f) => `@${f.name}`) ?? []),
    ...(guest === undefined ? [] : [`@${guest?.name ?? "Pip"}`]),
  ];

  const takeRef = useRef(take);
  takeRef.current = take;

  // Drop anywhere: a file dragged over the window shows a target over the
  // whole chat, and a drop outside the field still attaches it.
  useEffect(() => {
    if (!dropAnywhere || !canAttach) {
      setWindowDrag(false);
      return;
    }
    const hasFiles = (e: DragEvent) => Array.from(e.dataTransfer?.types ?? []).includes("Files");
    const over = (e: DragEvent) => {
      if (!hasFiles(e)) return;
      e.preventDefault();
      if (e.dataTransfer) e.dataTransfer.dropEffect = "copy";
      setWindowDrag(true);
    };
    const leave = (e: DragEvent) => {
      if (!e.relatedTarget) setWindowDrag(false);
    };
    const drop = (e: DragEvent) => {
      setWindowDrag(false);
      if (e.defaultPrevented || !hasFiles(e)) return;
      e.preventDefault();
      void takeRef.current(droppedFiles(e.dataTransfer));
    };
    const end = () => setWindowDrag(false);
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", drop);
    window.addEventListener("dragend", end);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", drop);
      window.removeEventListener("dragend", end);
    };
  }, [dropAnywhere, canAttach]);

  // Paste anywhere: ⌘V with nothing editable focused, such as after clicking
  // in the transcript, still attaches a copied screenshot or image. The field
  // handles its own pastes, and other fields keep theirs.
  useEffect(() => {
    if (!dropAnywhere || !canAttach) return;
    // WebKit enables Edit > Paste (and so ⌘V) outside a text field only when
    // a beforepaste handler cancels the event.
    const before = (e: Event) => {
      if (!isEditable(e.target)) e.preventDefault();
    };
    const paste = (e: ClipboardEvent) => {
      if (e.defaultPrevented || isEditable(e.target)) return;
      const files = takesFiles ? droppedFiles(e.clipboardData) : imageFiles(e.clipboardData);
      if (!files.length) return;
      e.preventDefault();
      rootRef.current?.querySelector("textarea")?.focus();
      void takeRef.current(files);
    };
    window.addEventListener("beforepaste", before);
    window.addEventListener("paste", paste);
    return () => {
      window.removeEventListener("beforepaste", before);
      window.removeEventListener("paste", paste);
    };
  }, [dropAnywhere, canAttach, takesFiles]);

  return (
    <Box ref={rootRef} data-pip-gaze="composer" sx={{ px: 3, pb: 2.5, pt: 1, flexShrink: 0 }}>
      {windowDrag && (
        <Box
          aria-hidden
          sx={{
            position: "fixed",
            inset: 0,
            zIndex: 1300,
            pointerEvents: "none",
            display: "grid",
            placeItems: "center",
            bgcolor: "color-mix(in srgb, var(--oh-content) 55%, transparent)",
            backdropFilter: "blur(2px)",
            animation: "oh-rise 120ms ease-out",
          }}
        >
          <Box
            sx={{
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              gap: 1,
              px: 6,
              py: 4,
              borderRadius: "18px",
              border: "2px dashed var(--oh-accent)",
              bgcolor: "var(--oh-elevated)",
              boxShadow: "var(--oh-shadow-card)",
            }}
          >
            <UploadIcon sx={{ fontSize: 38, color: "var(--oh-accent)" }} />
            <Typography sx={{ fontSize: 17, fontWeight: 600 }}>Drop to attach</Typography>
            <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>PDFs, text, code and images</Typography>
          </Box>
        </Box>
      )}
      <Box
        onDragOver={(e) => {
          if (!canAttach || !Array.from(e.dataTransfer.types).includes("Files")) return;
          e.preventDefault();
          e.dataTransfer.dropEffect = "copy";
          setDragging(true);
        }}
        onDragLeave={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setDragging(false);
        }}
        onDrop={(e) => {
          if (!canAttach) return;
          e.preventDefault();
          setDragging(false);
          setWindowDrag(false);
          void take(takesFiles ? droppedFiles(e.dataTransfer) : imageFiles(e.dataTransfer));
        }}
        sx={{
          maxWidth: home ? "none" : 800,
          mx: "auto",
          borderRadius: home ? "18px" : "16px",
          bgcolor: "var(--oh-elevated)",
          boxShadow: dragging
            ? "0 0 0 2px var(--oh-accent), 0 0 0 5px var(--oh-accent-ring), var(--oh-shadow-card)"
            : "var(--oh-shadow-card)",
          transition: "box-shadow 160ms",
          "&:focus-within": {
            boxShadow: "0 0 0 1px var(--oh-accent), 0 0 0 4px var(--oh-accent-ring), var(--oh-shadow-card)",
          },
        }}
      >
        {(attached.length > 0 || attachedFiles.length > 0 || reading.length > 0 || problem) && (
          <Box sx={{ px: 1.5, pt: 1.25 }}>
            {(attachedFiles.length > 0 || reading.length > 0) && (
              <Box
                role="list"
                aria-label="Attached files"
                sx={{ display: "flex", flexWrap: "wrap", gap: 1, mb: attached.length ? 1 : 0 }}
              >
                {attachedFiles.map((file, i) => (
                  <FileChip
                    key={file.mention ?? `${file.name}-${file.size}`}
                    file={file}
                    onRemove={() => {
                      setProblem(null);
                      onFilesChange?.(attachedFiles.filter((_, j) => j !== i));
                      if (file.mention) onChange(dropToken(value, file.mention));
                    }}
                  />
                ))}
                {reading.map((name, i) => (
                  <Box
                    key={`reading-${i}`}
                    role="listitem"
                    aria-busy="true"
                    sx={{
                      display: "flex",
                      alignItems: "center",
                      height: 44,
                      px: 1.5,
                      borderRadius: "10px",
                      border: "0.5px dashed var(--oh-separator)",
                      fontSize: 13,
                      color: "var(--oh-label-2)",
                    }}
                  >
                    Reading {name}…
                  </Box>
                ))}
              </Box>
            )}
            {attached.length > 0 && (
              <Box role="list" aria-label="Attached images" sx={{ display: "flex", flexWrap: "wrap", gap: 1 }}>
                {attached.map((src, i) => (
                  <Box
                    key={`${i}-${src.length}`}
                    role="listitem"
                    sx={{ position: "relative", "&:hover .oh-remove, &:focus-within .oh-remove": { opacity: 1 } }}
                  >
                    <Box
                      component="img"
                      src={src}
                      alt={`Attached image ${i + 1}`}
                      sx={{
                        display: "block",
                        width: 56,
                        height: 56,
                        objectFit: "cover",
                        borderRadius: "8px",
                        border: "0.5px solid var(--oh-separator)",
                        opacity: imagesAllowed ? 1 : 0.55,
                      }}
                    />
                    <IconButton
                      className="oh-remove"
                      aria-label={`Remove image ${i + 1}`}
                      onClick={() => {
                        setProblem(null);
                        onImagesChange?.(attached.filter((_, j) => j !== i));
                      }}
                      sx={{
                        position: "absolute",
                        top: -7,
                        right: -7,
                        width: 20,
                        height: 20,
                        opacity: 0.85,
                        bgcolor: "var(--oh-label)",
                        color: "var(--oh-content)",
                        "&:hover": { bgcolor: "var(--oh-label)", opacity: 1 },
                        "& svg": { fontSize: 15 },
                      }}
                    >
                      <CloseIcon />
                    </IconButton>
                  </Box>
                ))}
              </Box>
            )}
            {attached.length > 0 && imageNote}
            {problem && (
              <Typography role="alert" sx={{ mt: 0.75, fontSize: 13, color: "var(--oh-red)" }}>
                {problem}
              </Typography>
            )}
          </Box>
        )}
        <DictationStrip now={voice.now} level={voice.level} note={voice.note} />
        {offer}
        <MentionMenu items={mention.items} active={mention.active} onHighlight={mention.setHighlight} onPick={(item) => void mention.pick(item)} />
        {guest !== undefined && mention.items.length === 0 && <GuestNote guest={guest} />}
        {matches.length > 0 && (
          <Box
            role="listbox"
            id="oh-slash-menu"
            aria-label="Skills"
            sx={{ px: 0.75, pt: 0.75, display: "flex", flexDirection: "column", gap: 0.25 }}
          >
            {matches.map((command, i) => (
              <Box
                key={command.name}
                role="option"
                id={`oh-slash-${command.name}`}
                aria-selected={i === active}
                onMouseDown={(e) => {
                  e.preventDefault();
                  complete(command);
                }}
                onMouseEnter={() => setHighlight(i)}
                sx={{
                  display: "flex",
                  alignItems: "baseline",
                  gap: 1,
                  px: 1,
                  py: 0.5,
                  borderRadius: "7px",
                  cursor: "pointer",
                  bgcolor: i === active ? "var(--oh-accent-soft)" : "transparent",
                }}
              >
                <Typography sx={{ fontSize: 13.5, fontWeight: 600, fontFamily: "var(--oh-mono, ui-monospace, Menlo, monospace)", color: i === active ? "var(--oh-accent)" : "var(--oh-label)" }}>
                  /{command.name}
                </Typography>
                <Typography noWrap sx={{ fontSize: 13, color: "var(--oh-label-2)", flex: 1, minWidth: 0 }}>
                  {command.description}
                </Typography>
                {command.source === "workspace" && (
                  <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)" }}>project</Typography>
                )}
              </Box>
            ))}
          </Box>
        )}
        {offering && (
          <Box
            role="note"
            aria-label="Suggested next step"
            sx={{ display: "flex", alignItems: "center", gap: 0.75, px: 2, pt: 1, mb: -0.75 }}
          >
            <Tooltip title={suggestionNote ?? "Suggested from your prompt and the last answer"}>
              <Box sx={{ display: "inline-flex", alignItems: "center", gap: 0.5, color: "var(--oh-accent)" }}>
                <SuggestIcon sx={{ fontSize: 16 }} />
                <Typography sx={{ fontSize: 12.5, fontWeight: 600 }}>Suggested next step</Typography>
              </Box>
            </Tooltip>
            <Box sx={{ flex: 1 }} />
            <SuggestionAction label="Use" keyHint="Tab" onClick={() => onAcceptSuggestion?.()} />
            <SuggestionAction label="Dismiss" keyHint="Esc" onClick={() => onDismissSuggestion?.()} />
          </Box>
        )}
        <InputBase
          inputRef={inputRef}
          fullWidth
          multiline
          maxRows={12}
          minRows={home ? 2 : 1}
          placeholder={offering ? suggestion! : busy && suggesting ? "Thinking of a next step…" : placeholder}
          value={value}
          disabled={disabled}
          onChange={(e) => {
            setCaret(e.target.selectionStart ?? e.target.value.length);
            write(e.target.value);
          }}
          onFocus={() => {
            visited.current = true;
          }}
          onSelect={(e) => setCaret((e.target as HTMLTextAreaElement).selectionStart)}
          // Behind the text, the same text with its mentions tinted.
          startAdornment={
            tokens.length > 0 ? (
              <Box
                aria-hidden
                sx={{ position: "absolute", inset: 0, zIndex: 0, overflow: "hidden", pointerEvents: "none", color: "transparent", px: "inherit", pt: "inherit", pb: "inherit" }}
              >
                <Box sx={{ whiteSpace: "pre-wrap", overflowWrap: "break-word", transform: `translateY(${-scrolled}px)` }}>
                  <MentionText text={value} tokens={tokens} />
                </Box>
              </Box>
            ) : undefined
          }
          onPaste={(e) => {
            if (!canAttach) return;
            const files = takesFiles ? droppedFiles(e.clipboardData) : imageFiles(e.clipboardData);
            if (!files.length) return;
            e.preventDefault();
            void take(files);
          }}
          onKeyDown={(e) => {
            if (mention.items.length > 0 && !e.nativeEvent.isComposing) {
              const n = mention.items.length;
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                mention.setHighlight((mention.active + (e.key === "ArrowDown" ? 1 : -1) + n) % n);
                return;
              }
              if ((e.key === "Tab" || e.key === "Enter") && !e.shiftKey) {
                e.preventDefault();
                void mention.pick(mention.items[mention.active]);
                return;
              }
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                mention.close();
                return;
              }
            }
            if (matches.length > 0 && !e.nativeEvent.isComposing) {
              if (e.key === "ArrowDown" || e.key === "ArrowUp") {
                e.preventDefault();
                const step = e.key === "ArrowDown" ? 1 : -1;
                setHighlight((active + step + matches.length) % matches.length);
                return;
              }
              if (e.key === "Tab" || (e.key === "Enter" && !e.shiftKey)) {
                e.preventDefault();
                complete(matches[active]);
                return;
              }
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                setDismissed(value);
                return;
              }
            }
            if (offering && !e.nativeEvent.isComposing) {
              if (e.key === "Tab" && !e.shiftKey) {
                e.preventDefault();
                onAcceptSuggestion?.();
                return;
              }
              if (e.key === "Escape") {
                e.preventDefault();
                e.stopPropagation();
                onDismissSuggestion?.();
                return;
              }
            }
            if (e.key === "Escape" && voice.active && !e.nativeEvent.isComposing) {
              e.preventDefault();
              e.stopPropagation();
              dictation.cancel();
              return;
            }
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              if (canSend) onSend();
            }
          }}
          sx={{
            px: home ? 2.5 : 2,
            pt: home ? 2 : 1.5,
            pb: 0.5,
            fontSize: home ? 18 : 16,
            lineHeight: 1.5,
            "& textarea": { position: "relative", zIndex: 1 },
          }}
          inputProps={{
            "aria-label": "Message",
            spellCheck: true,
            onScroll: (e: React.UIEvent<HTMLTextAreaElement>) => setScrolled(e.currentTarget.scrollTop),
            role: matches.length > 0 ? "combobox" : undefined,
            "aria-expanded": matches.length > 0 ? true : undefined,
            "aria-controls": matches.length > 0 ? "oh-slash-menu" : undefined,
            "aria-activedescendant": matches.length > 0 ? `oh-slash-${matches[active].name}` : undefined,
            ...mentionAria(mention.items.length, mention.active),
          }}
        />
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, px: home ? 1.75 : 1.25, pb: home ? 1.75 : 1.25, minHeight: 40 }}>
          {(onImagesChange || takesFiles) && (
            <>
              {takesFiles ? (
                <AttachButton
                  count={attached.length + attachedFiles.length}
                  disabled={!canAttach || attachedFiles.length >= MAX_FILES}
                  ariaLabel="Attach files"
                  tooltip="Attach PDFs, text, code or images. You can also paste them, drop them anywhere, or type @."
                  onClick={() => fileRef.current?.click()}
                />
              ) : (
                <AttachButton
                  count={attached.length}
                  image
                  disabled={!canAttach || attached.length >= MAX_IMAGES}
                  ariaLabel="Attach images"
                  tooltip="Attach images. You can also paste or drop them here."
                  onClick={() => fileRef.current?.click()}
                />
              )}
              <input
                ref={fileRef}
                type="file"
                accept={takesFiles ? undefined : IMAGE_TYPES.join(",")}
                multiple
                hidden
                data-testid="image-input"
                onChange={(e) => {
                  void take(Array.from(e.target.files ?? []));
                  e.target.value = "";
                }}
              />
            </>
          )}
          {modelControl}
          {modelControl && accessories && (
            <Box sx={{ width: "1px", height: 22, mx: 0.5, bgcolor: "var(--oh-separator)", flexShrink: 0 }} />
          )}
          {accessories}
          <Box sx={{ flex: 1 }} />
          {!busy && !voice.active && value.includes("\n") === false && value.length > 0 && (
            <Typography variant="caption" sx={{ color: "var(--oh-label-3)", mr: 0.5 }}>
              Return to send, Shift-Return for a new line
            </Typography>
          )}
          {voice.offered && !busy && <MicButton active={voice.active} disabled={!!disabled} large={home} onClick={dictate} />}
          {voice.offered && !busy && !voice.active && onTalk && <MicButton talk active={false} disabled={!!disabled} large={home} onClick={onTalk} />}
          {busy ? (
            <Tooltip title="Stop (⌘.)">
              <IconButton
                onClick={onStop}
                aria-label="Stop"
                sx={{
                  width: home ? 40 : 34,
                  height: home ? 40 : 34,
                  borderRadius: "50%",
                  bgcolor: "var(--oh-label)",
                  color: "var(--oh-content)",
                  "&:hover": { bgcolor: "var(--oh-label)", color: "var(--oh-content)", opacity: 0.85 },
                }}
              >
                <StopIcon sx={{ fontSize: 18 }} />
              </IconButton>
            </Tooltip>
          ) : (
            <IconButton
              onClick={onSend}
              disabled={!canSend}
              aria-label="Send"
              sx={{
                flexShrink: 0,
                width: home ? 40 : 34,
                height: home ? 40 : 34,
                borderRadius: "50%",
                bgcolor: "var(--oh-accent)",
                boxShadow: "0 1px 2px rgba(8,40,32,0.2)",
                color: "var(--oh-on-accent)",
                transition: "transform 120ms, opacity 120ms",
                "&:hover": { bgcolor: "var(--oh-accent)", color: "var(--oh-on-accent)", filter: "brightness(1.08)" },
                "&:active": { transform: "scale(0.92)" },
                "&.Mui-disabled": { bgcolor: "var(--oh-fill-2)", color: "var(--oh-label-3)" },
              }}
            >
              <ArrowUpIcon sx={{ fontSize: home ? 24 : 21 }} />
            </IconButton>
          )}
        </Box>
      </Box>
    </Box>
  );
}

/** Says who answers when a message names someone else. */
function GuestNote({ guest }: { guest: Profile | null }) {
  return (
    <Box role="status" sx={{ display: "flex", alignItems: "center", gap: 0.75, px: 2, pt: 1, mb: -0.5 }}>
      <AssistantBird who={guest} size={24} />
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
        <Box component="span" sx={{ fontWeight: 600, color: "var(--oh-label)" }}>
          {guest?.name ?? "Pip"}
        </Box>{" "}
        answers this message only
      </Typography>
    </Box>
  );
}

/** The round + that attaches files, with a count once some are attached. */
function AttachButton({
  count,
  image = false,
  disabled,
  ariaLabel,
  tooltip,
  onClick,
}: {
  count: number;
  image?: boolean;
  disabled: boolean;
  ariaLabel: string;
  tooltip: string;
  onClick: () => void;
}) {
  return (
    <Tooltip title={tooltip}>
      <span style={{ position: "relative", display: "inline-flex" }}>
        <IconButton
          onClick={onClick}
          disabled={disabled}
          aria-label={count ? `${ariaLabel}, ${count} attached` : ariaLabel}
          sx={{
            width: 34,
            height: 34,
            borderRadius: "50%",
            border: "1px solid var(--oh-separator)",
            color: count ? "var(--oh-accent)" : "var(--oh-label)",
            bgcolor: count ? "var(--oh-accent-soft)" : "transparent",
            "&:hover": { bgcolor: "var(--oh-fill)", color: "var(--oh-label)" },
          }}
        >
          {image ? <ImageIcon sx={{ fontSize: 19 }} /> : <AttachIcon sx={{ fontSize: 22 }} />}
        </IconButton>
        {count > 0 && (
          <Box
            component="span"
            aria-hidden
            sx={{
              position: "absolute",
              top: -4,
              right: -4,
              minWidth: 16,
              height: 16,
              px: 0.4,
              borderRadius: 8,
              bgcolor: "var(--oh-accent)",
              color: "var(--oh-on-accent)",
              fontSize: 11,
              lineHeight: "16px",
              textAlign: "center",
            }}
          >
            {count}
          </Box>
        )}
      </span>
    </Tooltip>
  );
}

/** A small text button beside a suggestion, with its key. */
function SuggestionAction({ label, keyHint, onClick }: { label: string; keyHint: string; onClick: () => void }) {
  return (
    <Box
      component="button"
      type="button"
      onMouseDown={(e: React.MouseEvent) => e.preventDefault()}
      onClick={onClick}
      sx={{
        all: "unset",
        cursor: "pointer",
        display: "inline-flex",
        alignItems: "center",
        gap: 0.5,
        fontSize: 12.5,
        color: "var(--oh-label-2)",
        borderRadius: "5px",
        px: 0.5,
        "&:hover": { color: "var(--oh-label)" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      {label}
      <Box
        component="kbd"
        sx={{
          fontFamily: "inherit",
          fontSize: 11.5,
          px: 0.5,
          borderRadius: "4px",
          border: "0.5px solid var(--oh-separator)",
          color: "var(--oh-label-3)",
        }}
      >
        {keyHint}
      </Box>
    </Box>
  );
}

interface ChipProps {
  icon: ReactNode;
  label: ReactNode;
  active?: boolean;
  onClick?: (e: React.MouseEvent<HTMLElement>) => void;
  tooltip?: string;
  disabled?: boolean;
  ariaLabel?: string;
}

/** A compact control in the composer's bottom row. */
export function ComposerChip({ icon, label, active, onClick, tooltip, disabled, ariaLabel }: ChipProps) {
  const chip = (
    <Box
      component="button"
      type="button"
      onClick={onClick}
      disabled={disabled}
      aria-label={ariaLabel}
      aria-pressed={active}
      sx={{
        all: "unset",
        display: "inline-flex",
        alignItems: "center",
        gap: 0.5,
        height: 26,
        px: 1,
        borderRadius: "7px",
        fontSize: 13,
        fontWeight: 500,
        whiteSpace: "nowrap",
        maxWidth: 220,
        color: active ? "var(--oh-accent)" : "var(--oh-label-2)",
        bgcolor: active ? "var(--oh-accent-soft)" : "transparent",
        transition: "background-color 120ms, color 120ms",
        "&:hover:not(:disabled)": { bgcolor: active ? "var(--oh-accent-soft)" : "var(--oh-fill)", color: active ? "var(--oh-accent)" : "var(--oh-label)" },
        "&:disabled": { opacity: 0.5 },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
        "& svg": { fontSize: 17 },
        "& .oh-chip-label": { overflow: "hidden", textOverflow: "ellipsis" },
      }}
    >
      {icon}
      <span className="oh-chip-label">{label}</span>
    </Box>
  );
  return tooltip ? (
    <Tooltip title={tooltip}>
      <span>{chip}</span>
    </Tooltip>
  ) : (
    chip
  );
}

/** The Tools button: opens the composer options (mode, tools, context, workspace). */
export function ComposerSummary({
  summary,
  label = "Tools",
  highlight = false,
  children,
}: {
  /** What the options are set to, as one line: shown as the button's tooltip. */
  summary: string;
  label?: string;
  /** Accent the button, for a mode other than plain chat. */
  highlight?: boolean;
  children: ReactNode;
}) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  return (
    <>
      <Tooltip title={summary}>
        <Box
          component="button"
          type="button"
          aria-label="Chat options"
          aria-haspopup="dialog"
          aria-expanded={!!anchor}
          onClick={(event: React.MouseEvent<HTMLElement>) => setAnchor(event.currentTarget)}
          sx={{
            all: "unset",
            display: "inline-flex",
            alignItems: "center",
            gap: 0.5,
            height: 34,
            px: 1.25,
            borderRadius: "10px",
            fontSize: 16,
            whiteSpace: "nowrap",
            color: highlight ? "var(--oh-accent)" : "var(--oh-label)",
            bgcolor: highlight || anchor ? "var(--oh-accent-soft)" : "transparent",
            cursor: "pointer",
            "&:hover": { bgcolor: highlight || anchor ? "var(--oh-accent-soft)" : "var(--oh-fill)" },
            "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
          }}
        >
          {label}
          <ExpandIcon sx={{ fontSize: 20, color: highlight ? "var(--oh-accent)" : "var(--oh-label-2)" }} />
        </Box>
      </Tooltip>
      <Popover
        open={!!anchor}
        anchorEl={anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: "top", horizontal: "left" }}
        transformOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{ paper: { sx: { mt: -0.75, p: 1.25, display: "flex", flexWrap: "wrap", gap: 0.75, maxWidth: 380 } } }}
      >
        <Typography sx={{ width: "100%", fontSize: 13, color: "var(--oh-label-2)", px: 0.5 }}>{summary}</Typography>
        {children}
      </Popover>
    </>
  );
}

/** A compact button for inside the composer: a name and a chevron. The model's, and the assistant's. */
export function ComposerModelButton({
  name,
  onClick,
  disabled,
  label = `Model: ${name}. Choose model`,
  strong = false,
}: {
  name: string;
  onClick: (el: HTMLElement) => void;
  disabled?: boolean;
  label?: string;
  /** Heavier type, for who you're talking to rather than what it runs on. */
  strong?: boolean;
}) {
  return (
    <Box
      component="button"
      type="button"
      aria-label={label}
      disabled={disabled}
      onClick={(e: React.MouseEvent<HTMLElement>) => onClick(e.currentTarget)}
      sx={{
        all: "unset",
        display: "inline-flex",
        alignItems: "center",
        gap: 0.5,
        height: 34,
        px: 1.25,
        minWidth: 0,
        // In a narrow window the model's name gives way first.
        flexShrink: strong ? 0 : 1,
        boxSizing: "border-box",
        maxWidth: strong ? 180 : 260,
        borderRadius: "10px",
        fontSize: 16,
        fontWeight: strong ? 600 : undefined,
        color: "var(--oh-label)",
        cursor: "pointer",
        "&:hover:not(:disabled)": { bgcolor: "var(--oh-fill)" },
        "&:disabled": { opacity: 0.55 },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      <Box component="span" sx={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
        {name}
      </Box>
      <ExpandIcon sx={{ fontSize: 20, color: "var(--oh-label-2)" }} />
    </Box>
  );
}

/** True for a text field, a text area or editable content, which take their own pastes. */
export function isEditable(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  if (target instanceof HTMLTextAreaElement) return !target.readOnly && !target.disabled;
  if (target instanceof HTMLInputElement) {
    const textual = ["text", "search", "url", "email", "password", "number", "tel", ""].includes(target.type);
    return textual && !target.readOnly && !target.disabled;
  }
  return false;
}

/** Shown in the composer when images are attached and the chosen model can't see. */
export function VisionWarning({
  model,
  source,
  onOverride,
  alternative,
  onSwitch,
  onFind,
}: {
  model: string;
  source: Vision["source"];
  onOverride: () => void;
  /** An installed model that can read images, offered in place of this one. */
  alternative?: string | null;
  onSwitch?: () => void;
  /** Opens the model library filtered to models that read images. */
  onFind?: () => void;
}) {
  const why =
    source === "server"
      ? "its server does not list vision among its capabilities"
      : source === "setting"
        ? "image input is turned off for it"
        : "nothing about it says it can read images";
  const next = alternative
    ? `Switch to ${alternative}, which can, or remove the images to send.`
    : onFind
      ? "None of your installed models can either. Get one that can, or remove the images to send."
      : "Pick a vision model, or remove the images to send.";
  return (
    <Box role="note" sx={{ mt: 0.75, display: "flex", alignItems: "baseline", columnGap: 1.5, rowGap: 0.5, flexWrap: "wrap" }}>
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", flexBasis: "100%" }}>
        {model} can't read images: {why}. {next}
      </Typography>
      {alternative && onSwitch && <LinkButton onClick={onSwitch}>Use {alternative}</LinkButton>}
      {!alternative && onFind && <LinkButton onClick={onFind}>Find a vision model</LinkButton>}
      <LinkButton onClick={onOverride} quiet={!!(alternative || onFind)}>
        {model} can see
      </LinkButton>
    </Box>
  );
}

function LinkButton({ onClick, quiet = false, children }: { onClick: () => void; quiet?: boolean; children: ReactNode }) {
  return (
    <Box
      component="button"
      type="button"
      onClick={onClick}
      sx={{
        all: "unset",
        cursor: "pointer",
        fontSize: 13,
        fontWeight: 600,
        color: quiet ? "var(--oh-label-2)" : "var(--oh-accent)",
        "&:hover": { textDecoration: "underline" },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
      }}
    >
      {children}
    </Box>
  );
}
