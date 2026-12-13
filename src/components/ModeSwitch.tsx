import { Box, Tooltip } from "@mui/material";

export type ChatMode = "chat" | "plan" | "goal";

const MODES: { id: ChatMode; label: string; tip: string }[] = [
  { id: "chat", label: "Chat", tip: "Talk, and the model uses tools when the task needs them, asking where Settings say to" },
  { id: "plan", label: "Plan", tip: "The model reads first, proposes a plan, and waits for your go-ahead before changing anything" },
  { id: "goal", label: "Goal", tip: "Send opens a goal: the agent keeps working, turn after turn, until a check passes or it runs out of turns" },
];

/** Chat, Plan or Goal, as a segmented control in the composer. ⇧⌘T moves to the next one. */
export function ModeSwitch({
  mode,
  onChange,
  disabled = false,
}: {
  mode: ChatMode;
  onChange: (mode: ChatMode) => void;
  disabled?: boolean;
}) {
  return (
    <Box
      role="radiogroup"
      aria-label="Mode"
      sx={{
        display: "inline-flex",
        p: "2px",
        gap: "2px",
        borderRadius: "8px",
        bgcolor: "var(--oh-fill)",
        opacity: disabled ? 0.5 : 1,
      }}
    >
      {MODES.map((m) => {
        const on = m.id === mode;
        return (
          <Tooltip key={m.id} title={`${m.tip} (⇧⌘T)`} enterDelay={500} describeChild>
            <Box
              component="button"
              type="button"
              role="radio"
              aria-checked={on}
              disabled={disabled}
              onClick={() => onChange(m.id)}
              onKeyDown={(e) => {
                if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
                e.preventDefault();
                const i = MODES.findIndex((x) => x.id === mode);
                const next = MODES[(i + (e.key === "ArrowRight" ? 1 : MODES.length - 1)) % MODES.length];
                onChange(next.id);
                (e.currentTarget.parentElement?.querySelectorAll("button")[MODES.indexOf(next)] as HTMLElement | undefined)?.focus();
              }}
              tabIndex={on ? 0 : -1}
              sx={{
                height: 24,
                px: 1.25,
                border: 0,
                borderRadius: "6px",
                font: "inherit",
                fontSize: 12,
                fontWeight: on ? 600 : 500,
                cursor: disabled ? "default" : "pointer",
                color: on ? (m.id === "chat" ? "var(--oh-label)" : "var(--oh-accent)") : "var(--oh-label-2)",
                bgcolor: on ? "var(--oh-elevated)" : "transparent",
                boxShadow: on ? "0 1px 2px rgba(0,0,0,0.12), 0 0 0 0.5px var(--oh-separator)" : "none",
                transition: "background-color 120ms, color 120ms",
                "&:hover": { color: on ? undefined : "var(--oh-label)" },
                "&:focus-visible": { outline: "3px solid var(--oh-accent-ring)" },
              }}
            >
              {m.label}
            </Box>
          </Tooltip>
        );
      })}
    </Box>
  );
}

/** The mode after `mode`, for ⇧⌘T. */
export function nextMode(mode: ChatMode): ChatMode {
  return mode === "chat" ? "plan" : mode === "plan" ? "goal" : "chat";
}
