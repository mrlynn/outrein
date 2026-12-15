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
import { LANE_ORDER, formatMs, laneLabel, stepWindow, visibleSteps, type Lane } from "../runLanes";
import { FailureAtlas } from "./FailureAtlas";
import { TokenToggle, TokenView } from "./TokenView";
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
    if (event.key === "ArrowRight") {
      event.preventDefault();
      event.stopPropagation();
      stepBy(1);
    } else if (event.key === "ArrowLeft") {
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
      aria-keyshortcuts="ArrowLeft ArrowRight Space"
      tabIndex={0}
      onKeyDown={onKeyDown}
      sx={{ display: "flex", flexDirection: "column", gap: 1.5, outline: "none" }}
    >
      <Transport
        playing={playing}
        speed={speed}
        title={current?.step.title ?? ""}
        place={`${cursor + 1} of ${visible.length}`}
        onPrev={() => stepBy(-1)}
        onNext={() => stepBy(1)}
        onPlay={() => setPlaying((value) => !value)}
        onSpeed={setSpeed}
      />
      <Box sx={{ display: "grid", gridTemplateColumns: "minmax(0, 1fr) minmax(260px, 320px)", gap: 2, alignItems: "start" }}>
        <Box sx={{ minWidth: 0 }}>
          {parentSteps && parentSteps.length > 0 && (
            <Divergence parent={parentSteps} child={steps} parentTitle={parentTitle ?? "Original"} />
          )}
          <Waterfall
            steps={steps}
            cursor={cursor}
            onPick={(index) => {
              setPlaying(false);
              setCursor(index);
            }}
          />
        </Box>
        <Box sx={{ minWidth: 0 }}>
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
      <Box sx={{ display: "flex", alignItems: "baseline", gap: 1 }}>
        <Typography sx={{ fontSize: 13, fontWeight: 650, color: "var(--oh-lane-subagent)" }}>Inside the subagent</Typography>
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)" }}>
          {modelSteps === 1 ? "1 model step" : `${modelSteps} model steps`} · {toolSteps === 1 ? "1 tool result" : `${toolSteps} tool results`} · its own context, not the main agent’s
        </Typography>
      </Box>
      <RunDebugger steps={children} replayable={false} nested />
    </Box>
  );
}

function waterfallTitle(title: string): string {
  const sent = title.match(/^Messages sent · turn (\d+)$/);
  if (sent?.[1]) return `Turn ${sent[1]}`;
  const model = title.match(/^Model turn(?: (\d+))?$/);
  if (model) return model[1] ? `Turn ${model[1]}` : "Reply";
  const tool = title.match(/^Tool call · (.+)$/);
  if (tool?.[1]) return tool[1];
  const result = title.match(/^Tool result · (.+)$/);
  if (result?.[1]) return result[1];
  const sub = title.match(/^Subagent · ([^·]+)/);
  if (sub?.[1]) return sub[1].trim();
  const repair = title.match(/^Repair · (.+)$/);
  if (repair?.[1]) return repair[1];
  return title;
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
  title,
  place,
  onPrev,
  onNext,
  onPlay,
  onSpeed,
}: {
  playing: boolean;
  speed: number;
  title: string;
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
        px: 1,
        py: 0.6,
        borderRadius: "var(--oh-radius-md)",
        bgcolor: "var(--oh-fill)",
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
      <Typography sx={{ ml: "auto", fontSize: 13, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }} noWrap>
        {place}
        <Box component="span" sx={{ mx: 0.75, color: "var(--oh-label-3)" }}>
          ·
        </Box>
        {title}
      </Typography>
    </Box>
  );
}

function Waterfall({ steps, cursor, onPick }: { steps: TraceStep[]; cursor: number; onPick: (cursor: number) => void }) {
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
  const ticks = [0, 0.25, 0.5, 0.75, 1];
  return (
    <Box aria-label="Waterfall" sx={{ display: "flex", flexDirection: "column", gap: 1.25 }}>
      <Box sx={{ position: "relative", height: 16, ml: "108px" }}>
        {ticks.map((t) => (
          <Typography
            key={t}
            sx={{
              position: "absolute",
              left: `${t * 100}%`,
              transform: t === 1 ? "translateX(-100%)" : t === 0 ? "none" : "translateX(-50%)",
              fontSize: 11,
              color: "var(--oh-label-2)",
              fontVariantNumeric: "tabular-nums",
              whiteSpace: "nowrap",
            }}
          >
            {formatMs(min + span * t)}
          </Typography>
        ))}
      </Box>
      {LANE_ORDER.map((lane) => {
        const rows = visible
          .map((item, cursorIndex) => ({ ...item, cursorIndex }))
          .filter((item) => item.lane === lane);
        if (rows.length === 0) return null;
        return (
          <Box key={lane}>
            <Typography sx={{ fontSize: 11, fontWeight: 650, letterSpacing: "0.06em", textTransform: "uppercase", color: laneVar(lane), mb: 0.35 }}>
              {laneLabel(lane)}
            </Typography>
            {rows.map((item) => {
              const window = stepWindow(item.step);
              const left = ((window.start - min) / span) * 100;
              const width = item.step.durationMs != null ? Math.max(((window.end - window.start) / span) * 100, 1.4) : 1.2;
              const on = item.cursorIndex === cursor;
              return (
                <Box
                  key={item.index}
                  component="button"
                  type="button"
                  aria-label={item.step.title}
                  aria-current={on ? "step" : undefined}
                  onClick={() => onPick(item.cursorIndex)}
                  sx={{
                    display: "grid",
                    gridTemplateColumns: "100px 1fr",
                    gap: 1,
                    alignItems: "center",
                    width: "100%",
                    border: 0,
                    p: 0,
                    py: 0.35,
                    bgcolor: on ? "var(--oh-fill-2)" : "transparent",
                    boxShadow: on ? `inset 2px 0 0 ${laneVar(lane)}` : "none",
                    borderRadius: "var(--oh-radius-xs)",
                    color: "inherit",
                    font: "inherit",
                    textAlign: "left",
                  }}
                >
                  <Typography sx={{ fontSize: 13, pl: 0.75 }} noWrap>
                    {waterfallTitle(item.step.title)}
                  </Typography>
                  <Box sx={{ position: "relative", height: 14, borderRadius: 99, bgcolor: "var(--oh-fill)" }}>
                    <Box
                      className={`oh-lane oh-lane-${lane}`}
                      title={item.step.durationMs != null ? formatMs(item.step.durationMs) : formatMs(item.step.atMs)}
                      sx={{
                        position: "absolute",
                        left: `${left}%`,
                        width: `${width}%`,
                        top: 2,
                        bottom: 2,
                        borderRadius: 99,
                        bgcolor: laneVar(lane),
                        boxShadow: on ? `0 0 0 2px color-mix(in srgb, ${laneVar(lane)} 35%, transparent)` : "none",
                      }}
                    />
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
  return (
    <Box className="oh-card" sx={{ p: 1.5, "&:hover": { transform: "none" } }}>
      <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mb: 1 }}>
        <Icon sx={{ fontSize: 18, color: laneVar(lane) }} />
        <Typography sx={{ fontSize: 15, fontWeight: 650 }}>{step.title}</Typography>
        <Typography sx={{ ml: "auto", fontSize: 12, color: "var(--oh-label-2)", fontVariantNumeric: "tabular-nums" }}>
          {step.durationMs != null ? formatMs(step.durationMs) : formatMs(step.atMs)}
        </Typography>
      </Box>
      {step.context && <ContextMeter fill={step.context} />}
      {step.request && <RequestView request={step.request} />}
      {step.response && (
        <ReplyView content={step.response.content} reason={step.response.doneReason} stats={step.response} tokens={step.response.tokens} />
      )}
      {calls.length > 0 && (
        <Box sx={{ mt: 1.25 }}>
          <QuietHeading>Tool calls and results</QuietHeading>
          {calls.map((item) => (
            <Typography key={item.index} sx={{ fontSize: 13, color: "var(--oh-label-2)", fontFamily: "var(--oh-mono)", whiteSpace: "pre-wrap" }}>
              {item.step.title}
              {item.step.body ? `\n${clipText(item.step.body, 240)}` : ""}
            </Typography>
          ))}
        </Box>
      )}
      {!step.request && !step.failure && (
        <Box component="pre" sx={preSx}>
          {step.body || "—"}
        </Box>
      )}
      {!!step.images?.length && (
        <Box sx={{ display: "flex", gap: 1, flexWrap: "wrap", mt: 1 }}>
          {step.images.map((img, i) => (
            <Box
              key={i}
              component="img"
              src={toDataUrl(img)}
              alt={`Thumbnail ${i + 1} from this step`}
              sx={{ maxWidth: 240, maxHeight: 240, borderRadius: "6px", boxShadow: "0 0 0 0.5px var(--oh-separator)" }}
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
  const magnify = windowPct < 18;
  return (
    <Box sx={{ mb: 1.25 }}>
      <Box sx={{ position: "relative", height: 8, borderRadius: 99, overflow: "hidden", bgcolor: "var(--oh-fill-2)" }} title={`${promptTokens} of ${fill.numCtx} context tokens`}>
        <Box
          sx={{
            position: "absolute",
            inset: 0,
            width: `${Math.max(windowPct, promptTokens > 0 ? 1.5 : 0)}%`,
            bgcolor: truncated ? "var(--oh-orange)" : "var(--oh-accent)",
          }}
        />
      </Box>
      {magnify && (
        <Box sx={{ display: "flex", height: 8, borderRadius: 99, overflow: "hidden", bgcolor: "var(--oh-fill-2)", mt: 0.6 }}>
          {promptParts.map((part) => (
            <Box key={part.key} title={`${part.label} ${part.tokens}`} sx={{ width: `${(part.tokens / mix) * 100}%`, bgcolor: part.color }} />
          ))}
        </Box>
      )}
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: 0.45, lineHeight: 1.4 }}>
        {parts.map((part) => `${part.label} ${part.tokens}`).join(" · ")} of {fill.numCtx.toLocaleString()}
        {counted ? `, scaled to ${fill.promptEvalCount} prompt tokens.` : ". Estimated — this step has no prompt_eval_count."}
        {magnify ? " The thin bar is the prompt inside the window. The bar under it is the mix." : ""}
      </Typography>
      {truncated && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-orange)", mt: 0.35, lineHeight: 1.4 }}>
          Ollama dropped part of the prompt. prompt_eval_count filled num_ctx.
        </Typography>
      )}
      {fill.compacted && (
        <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", mt: 0.35 }}>
          The harness shortened older tool output before sending this turn.
        </Typography>
      )}
    </Box>
  );
}

export function RequestView({ request }: { request: StepRequest }) {
  const options = request.options;
  const bits = [`num_ctx ${options.numCtx}`];
  if (options.temperature != null) bits.push(`temperature ${options.temperature}`);
  if (options.topP != null) bits.push(`top_p ${options.topP}`);
  if (options.topK != null) bits.push(`top_k ${options.topK}`);
  if (options.seed != null) bits.push(`seed ${options.seed}`);
  if (options.numPredict != null) bits.push(`num_predict ${options.numPredict}`);
  if (options.think != null) bits.push(options.think ? "think on" : "think off");
  if (options.keepAlive) bits.push(`keep_alive ${options.keepAlive}`);
  if (options.maxTokens != null) bits.push(`max_tokens ${options.maxTokens}`);
  return (
    <Box>
      <QuietHeading>Messages sent</QuietHeading>
      <Box sx={{ display: "flex", flexDirection: "column", gap: 0.6 }}>
        {request.messages.map((message, index) => (
          <MessageBlock key={`${message.role}-${index}`} message={message} />
        ))}
      </Box>
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: 0.6 }}>{bits.join(" · ")}</Typography>
      {request.tools && request.tools.length > 0 && (
        <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>{request.tools.length} tool schemas sent with this turn</Typography>
      )}
    </Box>
  );
}

function MessageBlock({ message }: { message: TraceMessage }) {
  const [open, setOpen] = useState(false);
  const long = message.content.length > 320;
  const text = long && !open ? `${message.content.slice(0, 320)}…` : message.content;
  return (
    <Box sx={{ px: 0.9, py: 0.55, borderRadius: "var(--oh-radius-xs)", bgcolor: "var(--oh-code)" }}>
      <Typography sx={{ fontSize: 11, fontWeight: 650, letterSpacing: "0.04em", textTransform: "uppercase", color: "var(--oh-label-2)" }}>
        {message.role}
        {message.tool_name ? ` · ${message.tool_name}` : ""}
      </Typography>
      <Typography sx={{ fontSize: 13, whiteSpace: "pre-wrap", fontFamily: "var(--oh-mono)", lineHeight: 1.4 }}>{text || "—"}</Typography>
      {message.tool_calls?.map((call, index) => (
        <Typography key={index} sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
          tool call {call.function.name}
        </Typography>
      ))}
      {long && (
        <Box component="button" type="button" onClick={() => setOpen((value) => !value)} sx={{ ...quietButton, mt: 0.4 }}>
          {open ? "Show less" : "Show the full message"}
        </Box>
      )}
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
  const times = [
    stats.promptEvalDuration != null ? `prompt eval ${ns(stats.promptEvalDuration)}` : null,
    stats.evalDuration != null ? `eval ${ns(stats.evalDuration)}` : null,
    stats.loadDuration != null ? `load ${ns(stats.loadDuration)}` : null,
    stats.evalCount != null ? `${stats.evalCount} tokens` : null,
  ].filter((item): item is string => item != null);
  return (
    <Box sx={{ mt: 1.1 }}>
      <QuietHeading>Reply</QuietHeading>
      <Box component="pre" sx={preSx}>
        {content.trim() ? content : "(no text)"}
      </Box>
      <TokenToggle pressed={showTokens} onToggle={() => setShowTokens((value) => !value)} />
      {showTokens && <TokenView lens={tokens ?? null} />}
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-2)", mt: 0.4 }}>
        {reason === "length"
          ? "The server stopped because the reply hit the length limit (done_reason length)."
          : reason
            ? `The server finished with done_reason ${reason}.`
            : "No done_reason was recorded."}
        {times.length > 0 ? ` ${times.join(" · ")}` : ""}
      </Typography>
    </Box>
  );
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
    <Box sx={{ mt: 1.5 }}>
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
    <Box sx={{ mb: 1.5 }}>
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
            <Typography sx={{ fontSize: 13, whiteSpace: "pre-wrap" }}>{clipText(step.body, 180)}</Typography>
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
    <Typography component="h3" sx={{ fontSize: 12, fontWeight: 650, letterSpacing: "0.04em", textTransform: "uppercase", color: "var(--oh-label-2)", mb: 0.4 }}>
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

function ns(value: number): string {
  const ms = value / 1e6;
  if (ms < 10) return `${ms.toFixed(1)} ms`;
  return `${Math.round(ms)} ms`;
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
    fontVariantNumeric: "tabular-nums",
    bgcolor: on ? "var(--oh-accent)" : "transparent",
    color: on ? "var(--oh-on-accent)" : "var(--oh-label-2)",
  };
}

const preSx = {
  m: 0,
  p: 1,
  borderRadius: "var(--oh-radius-xs)",
  bgcolor: "var(--oh-code)",
  fontFamily: "var(--oh-mono)",
  fontSize: 13,
  lineHeight: 1.45,
  whiteSpace: "pre-wrap",
  maxHeight: 180,
  overflow: "auto",
};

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
};
