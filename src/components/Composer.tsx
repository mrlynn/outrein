import { useRef, useState, type ReactNode, type Ref } from "react";
import { Box, IconButton, InputBase, Popover, Tooltip, Typography } from "@mui/material";
import ArrowUpIcon from "@mui/icons-material/ArrowUpwardRounded";
import StopIcon from "@mui/icons-material/StopRounded";
import ImageIcon from "@mui/icons-material/ImageOutlined";
import CloseIcon from "@mui/icons-material/CloseRounded";
import { addImages, imageFiles, IMAGE_TYPES, MAX_IMAGES } from "../ui/images";
import type { Vision } from "../api";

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
  /** False blocks sending while images are attached. */
  imagesAllowed?: boolean;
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
  imagesAllowed = true,
}: Props) {
  const [dragging, setDragging] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const attached = images ?? [];
  const canAttach = !!onImagesChange && !disabled && !busy;
  const canSend =
    (!!value.trim() || attached.length > 0) && !disabled && !busy && (attached.length === 0 || imagesAllowed);

  const take = async (files: File[]) => {
    if (!onImagesChange || !files.length) return;
    const { images: next, problems } = await addImages(attached, files);
    setProblem(problems[0] ?? null);
    if (next.length !== attached.length) onImagesChange(next);
  };

  return (
    <Box sx={{ px: 3, pb: 2.5, pt: 1, flexShrink: 0 }}>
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
          void take(imageFiles(e.dataTransfer));
        }}
        sx={{
          maxWidth: 800,
          mx: "auto",
          borderRadius: "14px",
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
        {(attached.length > 0 || problem) && (
          <Box sx={{ px: 1.5, pt: 1.25 }}>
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
                        "& svg": { fontSize: 13 },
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
              <Typography role="alert" sx={{ mt: 0.75, fontSize: 12, color: "var(--oh-red)" }}>
                {problem}
              </Typography>
            )}
          </Box>
        )}
        <InputBase
          inputRef={inputRef}
          fullWidth
          multiline
          maxRows={12}
          minRows={1}
          placeholder={placeholder}
          value={value}
          disabled={disabled}
          onChange={(e) => onChange(e.target.value)}
          onPaste={(e) => {
            if (!canAttach) return;
            const files = imageFiles(e.clipboardData);
            if (!files.length) return;
            e.preventDefault();
            void take(files);
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              if (canSend) onSend();
            }
          }}
          sx={{ px: 2, pt: 1.5, pb: 0.5, fontSize: 14, lineHeight: 1.5 }}
          inputProps={{ "aria-label": "Message", spellCheck: true }}
        />
        <Box sx={{ display: "flex", alignItems: "center", gap: 0.5, px: 1, pb: 1, minHeight: 36 }}>
          {onImagesChange && (
            <>
              <ComposerChip
                icon={<ImageIcon />}
                label={attached.length ? `${attached.length}` : "Image"}
                active={attached.length > 0}
                disabled={!canAttach || attached.length >= MAX_IMAGES}
                ariaLabel="Attach images"
                tooltip="Attach images. You can also paste or drop them here."
                onClick={() => fileRef.current?.click()}
              />
              <input
                ref={fileRef}
                type="file"
                accept={IMAGE_TYPES.join(",")}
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
          {accessories}
          <Box sx={{ flex: 1 }} />
          {!busy && value.includes("\n") === false && value.length > 0 && (
            <Typography variant="caption" sx={{ color: "var(--oh-label-3)", mr: 0.5 }}>
              Return to send, Shift-Return for a new line
            </Typography>
          )}
          {busy ? (
            <Tooltip title="Stop (⌘.)">
              <IconButton
                onClick={onStop}
                aria-label="Stop"
                sx={{
                  width: 28,
                  height: 28,
                  borderRadius: "50%",
                  bgcolor: "var(--oh-label)",
                  color: "var(--oh-content)",
                  "&:hover": { bgcolor: "var(--oh-label)", color: "var(--oh-content)", opacity: 0.85 },
                }}
              >
                <StopIcon sx={{ fontSize: 16 }} />
              </IconButton>
            </Tooltip>
          ) : (
            <IconButton
              onClick={onSend}
              disabled={!canSend}
              aria-label="Send"
              sx={{
                width: 28,
                height: 28,
                borderRadius: "50%",
                bgcolor: "var(--oh-accent)",
                color: "#fff",
                transition: "transform 120ms, opacity 120ms",
                "&:hover": { bgcolor: "var(--oh-accent)", color: "#fff", filter: "brightness(1.08)" },
                "&:active": { transform: "scale(0.92)" },
                "&.Mui-disabled": { bgcolor: "var(--oh-fill-2)", color: "var(--oh-label-3)" },
              }}
            >
              <ArrowUpIcon sx={{ fontSize: 18 }} />
            </IconButton>
          )}
        </Box>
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
        fontSize: 12,
        fontWeight: 500,
        whiteSpace: "nowrap",
        maxWidth: 220,
        color: active ? "var(--oh-accent)" : "var(--oh-label-2)",
        bgcolor: active ? "var(--oh-accent-soft)" : "transparent",
        transition: "background-color 120ms, color 120ms",
        "&:hover:not(:disabled)": { bgcolor: active ? "var(--oh-accent-soft)" : "var(--oh-fill)", color: active ? "var(--oh-accent)" : "var(--oh-label)" },
        "&:disabled": { opacity: 0.5 },
        "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
        "& svg": { fontSize: 15 },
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

/** One summary line that opens the composer options, instead of a row of chips. */
export function ComposerSummary({ summary, children }: { summary: string; children: ReactNode }) {
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  return (
    <>
      <ComposerChip
        icon={null}
        label={summary}
        active={!!anchor}
        ariaLabel="Chat options"
        tooltip="Tools, context, workspace, and profile"
        onClick={(event) => setAnchor(event.currentTarget)}
      />
      <Popover
        open={!!anchor}
        anchorEl={anchor}
        onClose={() => setAnchor(null)}
        anchorOrigin={{ vertical: "top", horizontal: "left" }}
        transformOrigin={{ vertical: "bottom", horizontal: "left" }}
        slotProps={{ paper: { sx: { mt: -0.75, p: 1, display: "flex", flexWrap: "wrap", gap: 0.5, maxWidth: 360 } } }}
      >
        {children}
      </Popover>
    </>
  );
}

/** Shown in the composer when images are attached and the chosen model can't see. */
export function VisionWarning({
  model,
  source,
  onOverride,
}: {
  model: string;
  source: Vision["source"];
  onOverride: () => void;
}) {
  const why =
    source === "server"
      ? "its server does not list vision among its capabilities"
      : source === "setting"
        ? "image input is turned off for it"
        : "nothing about it says it can read images";
  return (
    <Box role="note" sx={{ mt: 0.75, display: "flex", alignItems: "baseline", gap: 1, flexWrap: "wrap" }}>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
        {model} can't read images: {why}. Pick a vision model, or remove the images to send.
      </Typography>
      <Box
        component="button"
        type="button"
        onClick={onOverride}
        sx={{ all: "unset", cursor: "pointer", fontSize: 12, fontWeight: 600, color: "var(--oh-accent)", "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" } }}
      >
        This model can see
      </Box>
    </Box>
  );
}
