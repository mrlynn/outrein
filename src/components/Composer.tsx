import { useState, type ReactNode, type Ref } from "react";
import { Box, IconButton, InputBase, Popover, Tooltip, Typography } from "@mui/material";
import ArrowUpIcon from "@mui/icons-material/ArrowUpwardRounded";
import StopIcon from "@mui/icons-material/StopRounded";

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
}

/** The floating message field at the bottom of a chat. */
export function Composer({ value, onChange, onSend, onStop, busy, disabled, placeholder, inputRef, accessories }: Props) {
  const canSend = !!value.trim() && !disabled && !busy;
  return (
    <Box sx={{ px: 3, pb: 2.5, pt: 1, flexShrink: 0 }}>
      <Box
        sx={{
          maxWidth: 800,
          mx: "auto",
          borderRadius: "14px",
          bgcolor: "var(--oh-elevated)",
          boxShadow: "var(--oh-shadow-card)",
          transition: "box-shadow 160ms",
          "&:focus-within": {
            boxShadow: "0 0 0 1px var(--oh-accent), 0 0 0 4px var(--oh-accent-ring), var(--oh-shadow-card)",
          },
        }}
      >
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
