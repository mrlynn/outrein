import { toDataUrl } from "../ui/images";
import { useEffect, useState, type ReactNode } from "react";
import { Box, Typography } from "@mui/material";
import SettingsOutlinedIcon from "@mui/icons-material/SettingsOutlined";
import ChatBubbleOutlineRoundedIcon from "@mui/icons-material/ChatBubbleOutlineRounded";
import HandymanOutlinedIcon from "@mui/icons-material/HandymanOutlined";
import SubdirectoryArrowRightRoundedIcon from "@mui/icons-material/SubdirectoryArrowRightRounded";
import ReportProblemOutlinedIcon from "@mui/icons-material/ReportProblemOutlined";
import FactCheckOutlinedIcon from "@mui/icons-material/FactCheckOutlined";
import AccountTreeOutlinedIcon from "@mui/icons-material/AccountTreeOutlined";
import SkipPreviousRoundedIcon from "@mui/icons-material/SkipPreviousRounded";
import SkipNextRoundedIcon from "@mui/icons-material/SkipNextRounded";
import PlayArrowRoundedIcon from "@mui/icons-material/PlayArrowRounded";
import PauseRoundedIcon from "@mui/icons-material/PauseRounded";
import type { ContextFill, ForkEdits, ForkFile, StepRequest, TraceMessage, TraceStep } from "../api";
import type { TokenLens } from "../tokens/lens";
import { LANE_ORDER, formatMsPlain, laneLabel, stepWindow, visibleSteps, type Lane } from "../runLanes";
import { FailureAtlas } from "./FailureAtlas";
import { TokenToggle, TokenView } from "./TokenView";
import { MarkdownText } from "./MessageBubble";
import { fillPercent, promptWasTruncated } from "../ui/contextFill";

const SPEEDS = [0.5, 1, 2, 4] as const;

interface Props {
  steps: TraceStep[];
  replayable: boolean;
  parentSteps?: TraceStep[];
  parentTitle?: string | null;
  forkFiles?: ForkFile[];
  initialStep?: number;
  forking?: boolean;
  stageNote?: string | null;
  onFork?: (stepIndex: number, edits: ForkEdits) => void;
  onStage?: () => void;
  /** Drawn inside another run, such as a subagent's. */
  nested?: boolean;
}

export function RunDebugger({
  steps,
  replayable,
  parentSteps,
  parentTitle,
  forkFiles,
  initialStep,
  forking,
  stageNote,
  onFork,
  onStage,
  nested = false,
}: Props) {
  const visible = visibleSteps(steps);
  const [cursor, setCursor] = useState(() => cursorFor(steps, initialStep));
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeed] = useState<(typeof SPEEDS)[number]>(1);
  const current = visible[cursor] ?? null;

  useEffect(() => {
    if (!playing) return;
    const timer = window.setInterval(() => {
      setCursor((value) => {
        if (value >= visible.length - 1) {
          setPlaying(false);
          return value;
        }
        return value + 1;
      });
    }, 900 / speed);
    return () => window.clearInterval(timer);
  }, [playing, speed, visible.length]);

  function stepBy(delta: number) {
    setPlaying(false);
    setCursor((value) => Math.min(visible.length - 1, Math.max(0, value + delta)));
  }

  function onKeyDown(event: React.KeyboardEvent<HTMLDivElement>) {
    const target = event.target as HTMLElement;
    const tag = target.tagName;
    if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable) return;
    if (event.key === "ArrowRight" || event.key === "ArrowDown") {
      event.preventDefault();
      event.stopPropagation();
      stepBy(1);
    } else if (event.key === "ArrowLeft" || event.key === "ArrowUp") {
      event.preventDefault();
      event.stopPropagation();
      stepBy(-1);
    } else if (event.key === " ") {
      event.preventDefault();
      event.stopPropagation();
      setPlaying((value) => !value);
    }
  }

  if (visible.length === 0) {
    return <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>No steps were recorded for this run.</Typography>;
  }

  return (
    <Box
      role="region"
      aria-label={nested ? "Subagent run debugger" : "Run debugger"}
      aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown Space"
      tabIndex={0}
      onKeyDown={onKeyDown}
      sx={{
        display: "flex",
        flexDirection: "column",
        gap: 1.5,
        outline: "none",
        ...(nested
          ? {}
          : {
              "@media (min-width: 1180px)": { minHeight: 0, flex: 1 },
            }),
      }}
    >
      <Transport
        playing={playing}
        speed={speed}
        place={`Step ${cursor + 1} of ${visible.length}`}
        onPrev={() => stepBy(-1)}
        onNext={() => stepBy(1)}
        onPlay={() => setPlaying((value) => !value)}
        onSpeed={setSpeed}
      />
      {parentSteps && parentSteps.length > 0 && (
        <Divergence parent={parentSteps} child={steps} parentTitle={parentTitle ?? "Original"} />
      )}
      <Box
        sx={{
          display: "grid",
          gridTemplateColumns: "1fr",
          gap: 2,
          alignItems: "stretch",
          ...(!nested
            ? {
                "@media (min-width: 1180px)": {
                  gridTemplateColumns: "minmax(260px, 340px) minmax(0, 1fr)",
                  minHeight: 0,
                  flex: 1,
                },
              }
            : {}),
        }}
      >
        <Box
          sx={{
            minWidth: 0,
            minHeight: 0,
            overflow: "visible",
            "@media (min-width: 1180px)": nested ? {} : { overflow: "auto", pr: 0.5 },
          }}
        >
          <Timeline
            steps={steps}
            cursor={cursor}
            onPick={(index) => {
              setPlaying(false);
              setCursor(index);
            }}
          />
        </Box>
        <Box
          sx={{
            minWidth: 0,
            minHeight: 0,
            overflow: "visible",
            "@media (min-width: 1180px)": nested ? {} : { overflow: "auto" },
            bgcolor: "var(--oh-elevated)",
            borderRadius: "var(--oh-radius-md)",
            boxShadow: "var(--oh-shadow-card)",
            p: 2.25,
          }}
        >
          {current && (
            <StepDetail
              step={current.step}
              lane={current.lane}
              steps={steps}
              stepIndex={current.index}
              replayable={replayable || nested}
              forkFiles={forkFiles}
              forking={forking}
              stageNote={stageNote}
              onFork={onFork}
              onStage={onStage}
            />
          )}
        </Box>
      </Box>
      {current && current.step.children && current.step.children.length > 0 && (
        <SubagentRun key={current.index} step={current.step} />
      )}
      <Box aria-live="polite" sx={{ position: "absolute", width: 1, height: 1, overflow: "hidden", clip: "rect(0 0 0 0)" }}>
        {playing ? "Playing. " : ""}
        {current?.step.title}
      </Box>
    </Box>
  );
}

/** A subagent's own run, drawn with the same debugger one level in. */
function SubagentRun({ step }: { step: TraceStep }) {
  const children = step.children ?? [];
  const modelSteps = children.filter((child) => child.kind === "model").length;
  const toolSteps = children.filter((child) => child.kind === "tool_result").length;
  return (
    <Box
      aria-label="Subagent run"
      sx={{
        mt: 0.5,
        pl: 1.5,
        borderLeft: "2px solid var(--oh-lane-subagent)",
        display: "flex",
        flexDirection: "column",
        gap: 1,
      }}
    >
      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1, flexWrap: "wrap" }}>
        <Typography sx={{ fontSize: 13, fontWeight: 650, color: "var(--oh-lane-subagent)" }}>Inside the subagent</Typography>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
          {modelSteps === 1 ? "1 model step" : `${modelSteps} model steps`} · {toolSteps === 1 ? "1 tool result" : `${toolSteps} tool results`} · its own context, not the main agent’s
        </Typography>
      </Box>
      <RunDebugger steps={children} replayable={false} nested />
    </Box>
  );
}

function cursorFor(steps: TraceStep[], initialStep?: number): number {
  const visible = visibleSteps(steps);
  if (initialStep == null) return 0;
  const pos = visible.findIndex((item) => item.index === initialStep);
  return pos >= 0 ? pos : 0;
}

function Transport({
  playing,
  speed,
  place,
  onPrev,
  onNext,
  onPlay,
  onSpeed,
}: {
  playing: boolean;
  speed: number;
  place: string;
  onPrev: () => void;
  onNext: () => void;
  onPlay: () => void;
  onSpeed: (speed: (typeof SPEEDS)[number]) => void;
}) {
  return (
    <Box
      sx={{
        display: "flex",
        alignItems: "center",
        gap: 0.75,
        flexWrap: "wrap",
        px: 1,
        py: 0.6,
        borderRadius: "var(--oh-radius-md)",
        bgcolor: "var(--oh-fill)",
        flexShrink: 0,
      }}
    >
      <IconButton label="Previous step" onClick={onPrev}>
        <SkipPreviousRoundedIcon sx={{ fontSize: 20 }} />
      </IconButton>
      <IconButton label={playing ? "Pause" : "Play"} pressed={playing} onClick={onPlay}>
        {playing ? <PauseRoundedIcon sx={{ fontSize: 20 }} /> : <PlayArrowRoundedIcon sx={{ fontSize: 20 }} />}
      </IconButton>
      <IconButton label="Next step" onClick={onNext}>
        <SkipNextRoundedIcon sx={{ fontSize: 20 }} />
      </IconButton>
      <Box role="group" aria-label="Playback speed" sx={{ display: "flex", gap: 0.25, ml: 0.5 }}>
        {SPEEDS.map((value) => (
          <Box
            key={value}
            component="button"
            type="button"
            aria-pressed={speed === value}
            onClick={() => onSpeed(value)}
            sx={speedChip(speed === value)}
          >
            {value}×
          </Box>
        ))}
      </Box>
      <Typography sx={{ ml: "auto", fontSize: 14, color: "var(--oh-label-2)" }}>{place}</Typography>
    </Box>
  );
}

function Timeline({ steps, cursor, onPick }: { steps: TraceStep[]; cursor: number; onPick: (cursor: number) => void }) {
  const visible = visibleSteps(steps);
  let min = Infinity;
  let max = 0;
  for (const item of visible) {
    const window = stepWindow(item.step);
    min = Math.min(min, window.start);
    max = Math.max(max, window.end);
  }
  if (!Number.isFinite(min)) min = 0;
  const span = Math.max(max - min, 1);
  return (
    <Box aria-label="Timeline" sx={{ display: "flex", flexDirection: "column", gap: 1.5 }}>
      {LANE_ORDER.map((lane) => {
        const rows = visible
          .map((item, cursorIndex) => ({ ...item, cursorIndex }))
          .filter((item) => item.lane === lane);
        if (rows.length === 0) return null;
        return (
          <Box key={lane}>
            <Typography sx={{ fontSize: 11, fontWeight: 650, letterSpacing: "0.06em", textTransform: "uppercase", color: laneVar(lane), mb: 0.45, px: 0.75 }}>
              {laneLabel(lane)}
            </Typography>
            {rows.map((item) => {
              const window = stepWindow(item.step);
              const left = ((window.start - min) / span) * 100;
              const width = item.step.durationMs != null ? Math.max(((window.end - window.start) / span) * 100, 2) : 2;
              const on = item.cursorIndex === cursor;
              const duration = item.step.durationMs != null ? formatMsPlain(item.step.durationMs) : null;
              return (
                <Box
                  key={item.index}
                  component="button"
                  type="button"
                  aria-label={item.step.title}
                  aria-current={on ? "step" : undefined}
                  onClick={() => onPick(item.cursorIndex)}
                  sx={{
                    display: "block",
                    width: "100%",
                    border: 0,
                    px: 1,
                    py: 0.7,
                    bgcolor: on ? "var(--oh-fill-2)" : "transparent",
                    boxShadow: on ? `inset 2px 0 0 ${laneVar(lane)}` : "none",
                    borderRadius: "var(--oh-radius-xs)",
                    color: "inherit",
                    font: "inherit",
                    textAlign: "left",
                    cursor: "pointer",
                  }}
                >
                  <Typography sx={{ fontSize: 14, fontWeight: on ? 650 : 500, lineHeight: 1.35, whiteSpace: "normal" }}>
                    {item.step.title}
                  </Typography>
                  <Box sx={{ display: "flex", alignItems: "center", gap: 1, mt: 0.45 }}>
                    <Box sx={{ position: "relative", flex: 1, height: 6, borderRadius: 99, bgcolor: "var(--oh-fill)" }}>
                      <Box
                        className={`oh-lane oh-lane-${lane}`}
                        sx={{
                          position: "absolute",
                          left: `${left}%`,
                          width: `${width}%`,
                          top: 0,
                          bottom: 0,
                          borderRadius: 99,
                          bgcolor: laneVar(lane),
                        }}
                      />
                    </Box>
                    {duration && (
                      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", flexShrink: 0 }}>{duration}</Typography>
                    )}
                  </Box>
                </Box>
              );
            })}
          </Box>
        );
      })}
    </Box>
  );
}

function StepDetail({
  step,
  lane,
  steps,
  stepIndex,
  replayable,
  forkFiles,
  forking,
  stageNote,
  onFork,
  onStage,
}: {
  step: TraceStep;
  lane: Lane;
  steps: TraceStep[];
  stepIndex: number;
  replayable: boolean;
  forkFiles?: ForkFile[];
  forking?: boolean;
  stageNote?: string | null;
  onFork?: (stepIndex: number, edits: ForkEdits) => void;
  onStage?: () => void;
}) {
  const Icon = laneIcon(lane);
  const calls = callsAfter(steps, stepIndex);
  const duration = step.durationMs != null ? formatMsPlain(step.durationMs) : null;
  return (
    <Box>
      <Box sx={{ display: "flex", alignItems: "flex-start", gap: 1, mb: 1.5 }}>
        <Icon sx={{ fontSize: 20, color: laneVar(lane), mt: 0.25, flexShrink: 0 }} />
        <Box sx={{ minWidth: 0, flex: 1 }}>
          <Typography sx={{ fontSize: 18, fontWeight: 650, lineHeight: 1.3 }}>{step.title}</Typography>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.25 }}>
            {laneLabel(lane)}
            {duration ? ` · ${duration}` : ""}
          </Typography>
        </Box>
      </Box>
      {step.response && (
        <ReplyView content={step.response.content} reason={step.response.doneReason} stats={step.response} tokens={step.response.tokens} />
      )}
      {!step.failure && step.body && (!step.request || !step.response) && (
        <Box sx={{ mt: step.response ? 1.5 : 0 }}>
          {step.kind === "model" && !step.response ? <QuietHeading>Reply</QuietHeading> : null}
          <BodyView text={step.body} markdown={step.kind === "model"} />
        </Box>
      )}
      {calls.length > 0 && (
        <Box sx={{ mt: 1.75 }}>
          <QuietHeading>Tool calls and results</QuietHeading>
          {calls.map((item) => (
            <Box key={item.index} sx={{ mb: 1.25 }}>
              <Typography sx={{ fontSize: 14, fontWeight: 600, mb: 0.4 }}>{item.step.title}</Typography>
              {item.step.body ? <BodyView text={item.step.body} /> : null}
            </Box>
          ))}
        </Box>
      )}
      {step.context && <ContextMeter fill={step.context} />}
      {step.request && (
        <Box sx={{ mt: 1.5 }}>
          <RequestView request={step.request} />
        </Box>
      )}
      {!step.failure && !step.body && !step.response && !step.request && (
        <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>This step has no recorded text.</Typography>
      )}
      {!!step.images?.length && (
        <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap", mt: 1.25 }}>
          {step.images.map((img, i) => (
            <Box
              key={i}
              component="img"
              src={toDataUrl(img)}
              alt={`Thumbnail ${i + 1} from this step`}
              sx={{ maxWidth: 320, maxHeight: 320, borderRadius: "6px", boxShadow: "0 0 0 0.5px var(--oh-separator)" }}
            />
          ))}
        </Box>
      )}
      {step.failure && (
        <Box sx={{ mt: 1.25 }}>
          <FailureAtlas failure={step.failure} />
        </Box>
      )}
      {step.kind === "model" && step.request && replayable && onFork && (
        <ForkForm request={step.request} busy={forking} onFork={(edits) => onFork(stepIndex, edits)} />
      )}
      {step.kind === "model" && !replayable && (
        <Typography sx={{ mt: 1.25, fontSize: 13, lineHeight: 1.45, color: "var(--oh-label-2)" }}>
          This run cannot be replayed exactly. It was saved before each step kept its full request.
        </Typography>
      )}
      {forkFiles && forkFiles.length > 0 && (
        <Box sx={{ mt: 1.5 }}>
          <QuietHeading>Files on the temporary copy</QuietHeading>
          {forkFiles.map((file) => (
            <Typography key={file.path} sx={{ fontSize: 13, fontFamily: "var(--oh-mono)" }}>
              {file.path}
              {file.deleted ? " · deleted" : ""}
            </Typography>
          ))}
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.5, lineHeight: 1.4 }}>
            The original folder was not modified. Stage the changes to review them against the real workspace.
          </Typography>
          {onStage && (
            <Box component="button" type="button" onClick={onStage} sx={quietButton}>
              Stage for review
            </Box>
          )}
          {stageNote && <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.75 }}>{stageNote}</Typography>}
        </Box>
      )}
    </Box>
  );
}

function ContextMeter({ fill }: { fill: ContextFill }) {
  const window = Math.max(fill.numCtx, 1);
  const parts = [
    { key: "system", label: "System", tokens: fill.system, color: "var(--oh-lane-setup)" },
    { key: "tools", label: "Tools", tokens: fill.tools, color: "var(--oh-lane-tool)" },
    { key: "history", label: "History", tokens: fill.history, color: "var(--oh-lane-model)" },
    { key: "reply", label: "Reply", tokens: fill.reply, color: "var(--oh-lane-result)" },
  ];
  const promptParts = parts.filter((part) => part.key !== "reply");
  const promptTokens = fill.promptEvalCount ?? promptParts.reduce((sum, part) => sum + part.tokens, 0);
  const mix = Math.max(promptParts.reduce((sum, part) => sum + part.tokens, 0), 1);
  const windowPct = fillPercent(promptTokens, window);
  const truncated = fill.truncated || promptWasTruncated(fill.promptEvalCount, fill.numCtx);
  const counted = fill.promptEvalCount != null;
  const [open, setOpen] = useState(false);
  return (
    <Box sx={{ mb: 1.5 }}>
      <Box sx={{ position: "relative", height: 8, borderRadius: 99, overflow: "hidden", bgcolor: "var(--oh-fill-2)" }}>
        <Box
          sx={{
            position: "absolute",
            inset: 0,
            width: `${Math.max(windowPct, promptTokens > 0 ? 1.5 : 0)}%`,
            bgcolor: truncated ? "var(--oh-orange)" : "var(--oh-accent)",
          }}
        />
      </Box>
      <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mt: 0.6, lineHeight: 1.45 }}>
        {fillWords(windowPct, truncated)}
      </Typography>
      {truncated && (
        <Typography sx={{ fontSize: 14, color: "var(--oh-orange)", mt: 0.35, lineHeight: 1.4 }}>
          The model dropped the start of the prompt because the window was full.
        </Typography>
      )}
      {fill.compacted && (
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mt: 0.35 }}>
          Older tool output was shortened before this turn was sent.
        </Typography>
      )}
      <Box component="button" type="button" aria-expanded={open} onClick={() => setOpen((value) => !value)} sx={{ ...quietButton, mt: 0.6 }}>
        {open ? "Hide window details" : "Window details"}
      </Box>
      {open && (
        <Box sx={{ mt: 0.75 }}>
          <Box sx={{ display: "flex", height: 8, borderRadius: 99, overflow: "hidden", bgcolor: "var(--oh-fill-2)", mb: 0.6 }}>
            {promptParts.map((part) => (
              <Box key={part.key} sx={{ width: `${(part.tokens / mix) * 100}%`, bgcolor: part.color }} />
            ))}
          </Box>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.45 }}>
            {parts.map((part) => `${part.label} ${part.tokens}`).join(" · ")} of {fill.numCtx.toLocaleString()}
            {counted ? `, counted as ${fill.promptEvalCount} prompt tokens.` : ". Estimated, because this step has no prompt count."}
          </Typography>
        </Box>
      )}
    </Box>
  );
}

function fillWords(pct: number, truncated: boolean): string {
  if (truncated) return "This prompt filled the model's window.";
  if (pct < 15) return "This prompt used a small part of the model's window.";
  if (pct < 50) return "This prompt used less than half of the model's window.";
  if (pct < 85) return "This prompt used most of the model's window.";
  return "This prompt nearly filled the model's window.";
}

export function RequestView({ request }: { request: StepRequest }) {
  const options = request.options;
  const bits = [`window ${options.numCtx}`];
  if (options.temperature != null) bits.push(`temperature ${options.temperature}`);
  if (options.topP != null) bits.push(`top_p ${options.topP}`);
  if (options.topK != null) bits.push(`top_k ${options.topK}`);
  if (options.seed != null) bits.push(`seed ${options.seed}`);
  if (options.numPredict != null) bits.push(`num_predict ${options.numPredict}`);
  if (options.think != null) bits.push(options.think ? "think on" : "think off");
  if (options.keepAlive) bits.push(`keep_alive ${options.keepAlive}`);
  if (options.maxTokens != null) bits.push(`max_tokens ${options.maxTokens}`);
  const system = request.messages.filter((message) => message.role === "system");
  const rest = request.messages.filter((message) => message.role !== "system");
  return (
    <Box sx={{ display: "flex", flexDirection: "column", gap: 0.75 }}>
      {system.map((message, index) => (
        <Fold key={`system-${index}`} title="System prompt" defaultOpen={false}>
          <BodyView text={message.content} />
        </Fold>
      ))}
      {request.tools && request.tools.length > 0 && (
        <Fold title={request.tools.length === 1 ? "1 tool schema" : `${request.tools.length} tool schemas`} defaultOpen={false}>
          <BodyView text={JSON.stringify(request.tools, null, 2)} />
        </Fold>
      )}
      <Fold title="Messages sent" defaultOpen={false}>
        <Box sx={{ display: "flex", flexDirection: "column", gap: 0.75 }}>
          {rest.map((message, index) => (
            <MessageBlock key={`${message.role}-${index}`} message={message} />
          ))}
        </Box>
      </Fold>
      <Fold title="Options" defaultOpen={false}>
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", lineHeight: 1.45 }}>{bits.join(" · ")}</Typography>
      </Fold>
    </Box>
  );
}

function Fold({ title, defaultOpen, children }: { title: string; defaultOpen: boolean; children: ReactNode }) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <Box sx={{ borderRadius: "var(--oh-radius-sm)", bgcolor: "var(--oh-fill)", px: 1.25, py: 0.85 }}>
      <Box
        component="button"
        type="button"
        aria-expanded={open}
        onClick={() => setOpen((value) => !value)}
        sx={{
          display: "flex",
          alignItems: "center",
          width: "100%",
          border: 0,
          bgcolor: "transparent",
          color: "inherit",
          font: "inherit",
          p: 0,
          cursor: "pointer",
          textAlign: "left",
        }}
      >
        <Typography sx={{ fontSize: 13, fontWeight: 650, letterSpacing: "0.02em" }}>{title}</Typography>
        <Typography sx={{ ml: "auto", fontSize: 13, color: "var(--oh-label-2)" }}>{open ? "Hide" : "Show"}</Typography>
      </Box>
      {open && <Box sx={{ mt: 0.85 }}>{children}</Box>}
    </Box>
  );
}

function MessageBlock({ message }: { message: TraceMessage }) {
  return (
    <Box sx={{ px: 1, py: 0.75, borderRadius: "var(--oh-radius-xs)", bgcolor: "var(--oh-code)" }}>
      <Typography sx={{ fontSize: 12, fontWeight: 650, letterSpacing: "0.04em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 0.35 }}>
        {message.role}
        {message.tool_name ? ` · ${message.tool_name}` : ""}
      </Typography>
      <BodyView text={message.content || "—"} />
      {message.tool_calls?.map((call, index) => (
        <Box key={index} sx={{ mt: 0.75 }}>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mb: 0.35 }}>Tool call · {call.function.name}</Typography>
          <BodyView text={typeof call.function.arguments === "string" ? call.function.arguments : JSON.stringify(call.function.arguments, null, 2)} />
        </Box>
      ))}
    </Box>
  );
}

function ReplyView({
  content,
  reason,
  stats,
  tokens,
}: {
  content: string;
  reason?: string | null;
  stats: { promptEvalDuration?: number | null; evalDuration?: number | null; loadDuration?: number | null; evalCount?: number | null };
  tokens?: TokenLens | null;
}) {
  const [showTokens, setShowTokens] = useState(false);
  const [showTimes, setShowTimes] = useState(false);
  const times = [
    stats.promptEvalDuration != null ? `prompt ${nsPlain(stats.promptEvalDuration)}` : null,
    stats.evalDuration != null ? `reply ${nsPlain(stats.evalDuration)}` : null,
    stats.loadDuration != null ? `load ${nsPlain(stats.loadDuration)}` : null,
  ].filter((item): item is string => item != null);
  return (
    <Box sx={{ mt: 0.25 }}>
      <QuietHeading>Reply</QuietHeading>
      {content.trim() ? <MarkdownText text={content} /> : <Typography sx={{ fontSize: 15, color: "var(--oh-label-2)" }}>The model sent no text on this turn.</Typography>}
      <Box sx={{ display: "flex", flexWrap: "wrap", gap: 1, mt: 1 }}>
        <TokenToggle pressed={showTokens} onToggle={() => setShowTokens((value) => !value)} />
        {times.length > 0 && (
          <Box component="button" type="button" aria-pressed={showTimes} onClick={() => setShowTimes((value) => !value)} sx={quietButton}>
            {showTimes ? "Hide timing" : "Timing"}
          </Box>
        )}
      </Box>
      {showTokens && <TokenView lens={tokens ?? null} />}
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.6, lineHeight: 1.45 }}>
        {reason === "length"
          ? "The server stopped because the reply hit the length limit."
          : reason === "stop"
            ? "The server finished the reply."
            : reason
              ? `The server finished with ${reason}.`
              : "No finish reason was recorded."}
        {showTimes && times.length > 0 ? ` ${times.join(" · ")}.` : ""}
      </Typography>
    </Box>
  );
}

function BodyView({ text, markdown = false }: { text: string; markdown?: boolean }) {
  const pretty = prettyJson(text);
  const shown = pretty ?? text;
  if (markdown && !pretty) {
    return (
      <Box>
        <MarkdownText text={text} />
        <CopyButton text={text} />
      </Box>
    );
  }
  return (
    <Box>
      <Box
        component="pre"
        sx={{
          m: 0,
          p: 1.25,
          borderRadius: "var(--oh-radius-xs)",
          bgcolor: "var(--oh-code)",
          boxShadow: "inset 0 0 0 0.5px var(--oh-separator)",
          fontFamily: pretty ? "var(--oh-mono)" : "var(--oh-font)",
          fontSize: pretty ? 13 : 15,
          lineHeight: 1.5,
          whiteSpace: "pre-wrap",
          wordBreak: "break-word",
        }}
      >
        {shown}
      </Box>
      <CopyButton text={shown} />
    </Box>
  );
}

function CopyButton({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <Box
      component="button"
      type="button"
      onClick={() => {
        void navigator.clipboard?.writeText(text).then(() => {
          setCopied(true);
          window.setTimeout(() => setCopied(false), 1200);
        });
      }}
      sx={{ ...quietButton, mt: 0.6 }}
    >
      {copied ? "Copied" : "Copy"}
    </Box>
  );
}

function prettyJson(text: string): string | null {
  const trimmed = text.trim();
  if (!trimmed.startsWith("{") && !trimmed.startsWith("[")) return null;
  try {
    return JSON.stringify(JSON.parse(trimmed), null, 2);
  } catch {
    return null;
  }
}

function ForkForm({ request, busy, onFork }: { request: StepRequest; busy?: boolean; onFork: (edits: ForkEdits) => void }) {
  const [open, setOpen] = useState(false);
  const originalSystem = request.messages.find((message) => message.role === "system")?.content ?? "";
  const [system, setSystem] = useState(originalSystem);
  const [messageIndex, setMessageIndex] = useState(0);
  const [messageContent, setMessageContent] = useState(request.messages[0]?.content ?? "");
  const toolIndexes = request.messages
    .map((message, index) => ({ message, index }))
    .filter((item) => item.message.role === "tool" || item.message.content.includes("<tool_result"));
  const [toolIndex, setToolIndex] = useState(toolIndexes[0]?.index ?? -1);
  const [toolResult, setToolResult] = useState(toolIndexes[0]?.message.content ?? "");
  const originalTemp = request.options.temperature ?? 0.8;
  const [temperature, setTemperature] = useState(String(originalTemp));
  const [topP, setTopP] = useState(optionText(request.options.topP));
  const [topK, setTopK] = useState(optionText(request.options.topK));
  const [seed, setSeed] = useState(optionText(request.options.seed));
  const [numPredict, setNumPredict] = useState(optionText(request.options.numPredict));

  function chooseMessage(index: number) {
    setMessageIndex(index);
    setMessageContent(request.messages[index]?.content ?? "");
  }

  function submit() {
    const edits: ForkEdits = {};
    if (system !== originalSystem) edits.systemPrompt = system;
    const originalMessage = request.messages[messageIndex]?.content ?? "";
    if (messageContent !== originalMessage) {
      edits.messageIndex = messageIndex;
      edits.messageContent = messageContent;
    }
    if (toolIndex >= 0 && toolResult !== (request.messages[toolIndex]?.content ?? "")) {
      edits.toolMessageIndex = toolIndex;
      edits.toolResult = toolResult;
    }
    const nextTemp = Number(temperature);
    if (Number.isFinite(nextTemp) && nextTemp !== originalTemp) edits.temperature = nextTemp;
    applyOptional(topP, request.options.topP, (value) => {
      edits.topP = value;
    }, () => {
      edits.clearTopP = true;
    });
    applyOptional(topK, request.options.topK, (value) => {
      edits.topK = value;
    }, () => {
      edits.clearTopK = true;
    }, true);
    applyOptional(seed, request.options.seed, (value) => {
      edits.seed = value;
    }, () => {
      edits.clearSeed = true;
    }, true);
    applyOptional(numPredict, request.options.numPredict, (value) => {
      edits.numPredict = value;
    }, () => {
      edits.clearNumPredict = true;
    }, true);
    onFork(edits);
  }

  return (
    <Box sx={{ mt: 1.75 }}>
      <Box component="button" type="button" aria-expanded={open} onClick={() => setOpen((value) => !value)} sx={quietButton}>
        Fork from here
      </Box>
      {open && (
        <Box sx={{ display: "flex", flexDirection: "column", gap: 0.8, mt: 1 }}>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.4 }}>
            Ollama chat is stateless, so this resends the saved messages up to this step, with your edits. Tools run on a temporary copy of the workspace.
          </Typography>
          <Field label="System prompt">
            <Box component="textarea" aria-label="System prompt" value={system} onChange={(event) => setSystem(event.target.value)} rows={4} sx={fieldSx} />
          </Field>
          <Field label="Message">
            <Box component="select" value={String(messageIndex)} onChange={(event) => chooseMessage(Number(event.target.value))} sx={fieldSx}>
              {request.messages.map((message, index) => (
                <option key={index} value={index}>
                  {index} · {message.role}
                </option>
              ))}
            </Box>
            <Box component="textarea" aria-label="Message text" value={messageContent} onChange={(event) => setMessageContent(event.target.value)} rows={3} sx={{ ...fieldSx, mt: 0.5 }} />
          </Field>
          {toolIndexes.length > 0 && (
            <Field label="Tool result">
              <Box component="select" value={toolIndex} onChange={(event) => {
                const index = Number(event.target.value);
                setToolIndex(index);
                setToolResult(request.messages[index]?.content ?? "");
              }} sx={fieldSx}>
                {toolIndexes.map((item) => (
                  <option key={item.index} value={item.index}>
                    {item.index} · {item.message.tool_name ?? "tool"}
                  </option>
                ))}
              </Box>
              <Box component="textarea" aria-label="Tool result text" value={toolResult} onChange={(event) => setToolResult(event.target.value)} rows={3} sx={{ ...fieldSx, mt: 0.5 }} />
            </Field>
          )}
          <Field label="Temperature">
            <Box component="input" type="number" min={0} max={2} step={0.1} value={temperature} onChange={(event) => setTemperature(event.target.value)} sx={fieldSx} />
          </Field>
          <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", lineHeight: 1.4 }}>
            Leave a sampling field empty to omit it. top_p is 0 to 1. top_k, seed, and num_predict are whole numbers.
          </Typography>
          <Box sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 0.8 }}>
            <Field label="top_p">
              <Box component="input" aria-label="Fork top_p" type="number" min={0} max={1} step={0.05} value={topP} onChange={(event) => setTopP(event.target.value)} sx={fieldSx} />
            </Field>
            <Field label="top_k">
              <Box component="input" aria-label="Fork top_k" type="number" min={1} step={1} value={topK} onChange={(event) => setTopK(event.target.value)} sx={fieldSx} />
            </Field>
            <Field label="seed">
              <Box component="input" aria-label="Fork seed" type="number" step={1} value={seed} onChange={(event) => setSeed(event.target.value)} sx={fieldSx} />
            </Field>
            <Field label="num_predict">
              <Box component="input" aria-label="Fork num_predict" type="number" min={1} step={1} value={numPredict} onChange={(event) => setNumPredict(event.target.value)} sx={fieldSx} />
            </Field>
          </Box>
          <Box component="button" type="button" disabled={busy} onClick={submit} sx={{ ...quietButton, color: "var(--oh-on-accent)", bgcolor: "var(--oh-accent)" }}>
            {busy ? "Forking…" : "Re-run from this step"}
          </Box>
        </Box>
      )}
    </Box>
  );
}

function Divergence({ parent, child, parentTitle }: { parent: TraceStep[]; child: TraceStep[]; parentTitle: string }) {
  const left = parent.filter((step) => step.kind === "model");
  const right = child.filter((step) => step.kind === "model");
  const count = Math.max(left.length, right.length);
  let divergeAt = -1;
  for (let i = 0; i < count; i += 1) {
    if ((left[i]?.body ?? "") !== (right[i]?.body ?? "")) {
      divergeAt = i + 1;
      break;
    }
  }
  return (
    <Box sx={{ mb: 0.5 }}>
      <Typography sx={{ fontSize: 15, fontWeight: 650, mb: 0.35 }}>
        {divergeAt < 0 ? "The model turns match." : `They diverge at model turn ${divergeAt}.`}
      </Typography>
      <Box sx={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 1 }}>
        <TurnColumn title={parentTitle} turns={left} other={right} />
        <TurnColumn title="This fork" turns={right} other={left} />
      </Box>
    </Box>
  );
}

function TurnColumn({ title, turns, other }: { title: string; turns: TraceStep[]; other: TraceStep[] }) {
  return (
    <Box sx={{ minWidth: 0 }}>
      <Typography sx={{ fontSize: 12, fontWeight: 650, color: "var(--oh-label-2)", mb: 0.4 }}>{title}</Typography>
      {turns.map((step, index) => {
        const differs = (other[index]?.body ?? "") !== step.body;
        return (
          <Box
            key={`${step.title}-${index}`}
            sx={{
              mb: 0.6,
              p: 0.8,
              borderRadius: "var(--oh-radius-xs)",
              bgcolor: differs ? "color-mix(in srgb, var(--oh-orange) 12%, var(--oh-code))" : "var(--oh-code)",
            }}
          >
            <Typography sx={{ fontSize: 12, fontWeight: 650 }}>{step.title}</Typography>
            <Typography sx={{ fontSize: 14, whiteSpace: "pre-wrap", lineHeight: 1.45 }}>{clipText(step.body, 280)}</Typography>
          </Box>
        );
      })}
    </Box>
  );
}

function callsAfter(steps: TraceStep[], index: number): { step: TraceStep; index: number }[] {
  if (steps[index]?.kind !== "model") return [];
  const out: { step: TraceStep; index: number }[] = [];
  for (let i = index + 1; i < steps.length; i += 1) {
    const step = steps[i];
    if (!step || step.kind === "model" || step.kind === "template") break;
    if (step.kind === "tool_call" || step.kind === "tool" || step.kind === "permission" || step.kind === "hook" || step.kind === "skill" || step.kind === "tool_result" || step.kind === "verify") {
      out.push({ step, index: i });
    }
  }
  return out;
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <Box>
      <Typography component="label" sx={{ display: "block", fontSize: 12, fontWeight: 650, color: "var(--oh-label-2)", mb: 0.3 }}>
        {label}
      </Typography>
      {children}
    </Box>
  );
}

function QuietHeading({ children }: { children: ReactNode }) {
  return (
    <Typography component="h3" sx={{ fontSize: 12, fontWeight: 650, letterSpacing: "0.04em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 0.6 }}>
      {children}
    </Typography>
  );
}

function IconButton({ label, pressed, onClick, children }: { label: string; pressed?: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <Box
      component="button"
      type="button"
      aria-label={label}
      aria-pressed={pressed}
      onClick={onClick}
      sx={{
        width: 28,
        height: 28,
        display: "grid",
        placeItems: "center",
        border: 0,
        borderRadius: 99,
        bgcolor: pressed ? "var(--oh-accent)" : "transparent",
        color: pressed ? "var(--oh-on-accent)" : "var(--oh-label)",
        p: 0,
      }}
    >
      {children}
    </Box>
  );
}

function laneIcon(lane: Lane): typeof SettingsOutlinedIcon {
  switch (lane) {
    case "setup":
      return SettingsOutlinedIcon;
    case "model":
      return ChatBubbleOutlineRoundedIcon;
    case "tool":
      return HandymanOutlinedIcon;
    case "subagent":
      return AccountTreeOutlinedIcon;
    case "result":
      return SubdirectoryArrowRightRoundedIcon;
    case "repair":
      return ReportProblemOutlinedIcon;
    case "verify":
      return FactCheckOutlinedIcon;
    default: {
      const unexpected: never = lane;
      return unexpected;
    }
  }
}

function laneVar(lane: Lane): string {
  switch (lane) {
    case "setup":
      return "var(--oh-lane-setup)";
    case "model":
      return "var(--oh-lane-model)";
    case "tool":
      return "var(--oh-lane-tool)";
    case "subagent":
      return "var(--oh-lane-subagent)";
    case "result":
      return "var(--oh-lane-result)";
    case "repair":
      return "var(--oh-lane-repair)";
    case "verify":
      return "var(--oh-lane-verify)";
    default: {
      const unexpected: never = lane;
      return unexpected;
    }
  }
}

function nsPlain(value: number): string {
  return formatMsPlain(value / 1e6);
}

function clipText(text: string, max: number): string {
  if (text.length <= max) return text;
  return `${text.slice(0, max)}…`;
}

function speedChip(on: boolean) {
  return {
    border: 0,
    borderRadius: 99,
    px: 0.7,
    py: 0.2,
    font: "inherit",
    fontSize: 12,
    bgcolor: on ? "var(--oh-accent)" : "transparent",
    color: on ? "var(--oh-on-accent)" : "var(--oh-label-2)",
  };
}

function optionText(value: number | null | undefined): string {
  return value == null ? "" : String(value);
}

function applyOptional(
  raw: string,
  original: number | null | undefined,
  assign: (value: number) => void,
  clear: () => void,
  integer = false,
) {
  const trimmed = raw.trim();
  if (!trimmed) {
    if (original != null) clear();
    return;
  }
  const next = integer ? Number.parseInt(trimmed, 10) : Number(trimmed);
  if (!Number.isFinite(next)) return;
  if (original == null || next !== original) assign(next);
}

const fieldSx = {
  width: "100%",
  boxSizing: "border-box",
  border: "0.5px solid var(--oh-separator)",
  borderRadius: "var(--oh-radius-xs)",
  bgcolor: "var(--oh-content)",
  color: "inherit",
  font: "inherit",
  fontSize: 13,
  p: 0.7,
  resize: "vertical",
};

const quietButton = {
  mt: 0.6,
  border: 0,
  bgcolor: "var(--oh-fill)",
  color: "var(--oh-label)",
  font: "inherit",
  fontSize: 13,
  fontWeight: 600,
  px: 1,
  py: 0.45,
  borderRadius: 99,
  cursor: "pointer",
};
