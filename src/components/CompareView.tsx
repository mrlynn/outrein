import { useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import AddIcon from "@mui/icons-material/AddRounded";
import ArrowUpwardIcon from "@mui/icons-material/ArrowUpwardRounded";
import BuildIcon from "@mui/icons-material/HandymanOutlined";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import PersonIcon from "@mui/icons-material/PersonOutlineRounded";
import { api, modelName, normalizeModelKey, type Conversation, type Fingerprint, type Message, type ModelEntry, type SpecRow } from "../api";
import { firstAtHome } from "../ui/place";
import { SamplingChip } from "./ModelPill";
import { useAgentRun, type RunStats } from "../useAgentRun";
import { useStickToBottom } from "../useStickToBottom";
import { MessageList } from "./MessageList";
import { Composer, ComposerChip } from "./Composer";
import { ModelMenu, ModelPill } from "./ModelPill";
import { MarkGlyph, ScreenFrame } from "./frame";
import { RadarChart } from "./RadarChart";
import { marksInOrder, type ModelMark } from "../ui/marks";
import { firstDivergence } from "../tokens/lens";
import { divergenceFrom } from "./TokenView";
interface Props {
  /** The two chats of an existing comparison, or null to start a new one. */
  group: Conversation[] | null;
  models: ModelEntry[];
  workspace: string | null;
  profileId: string | null;
  profileName: string | null;
  initialUseTools: boolean;
  onChooseWorkspace: () => void;
  onCreated: (convs: Conversation[]) => void;
  onActivity: () => void;
  /** Hub or library ids to include in the spec table, up to four with the live models. */
  libraryIds?: string[];
  /** Changes to put these model keys in the first panes, such as the model in use and a new release. */
  seedPanes?: { token: number; keys: string[] };
  active?: boolean;
  /** A prompt brought over from Chat, placed in the composer once. */
  seedPrompt?: string | null;
  onSaveProbe?: (prompt: string) => void;
  preview?: { names: string[]; rows: SpecRow[]; replies: string[]; fingerprints?: Fingerprint[] };
}

function basename(path: string): string {
  return path.split("/").filter(Boolean).pop() ?? path;
}

function Stats({
  stats,
  faster,
  prompt,
  onSaveProbe,
}: {
  stats: RunStats | null;
  faster: boolean;
  prompt: string | null;
  onSaveProbe?: (prompt: string) => void;
}) {
  if (!stats) return null;
  const parts = [
    stats.tokensPerSecond !== null ? `${stats.tokensPerSecond.toFixed(1)} tok/s` : null,
    `${stats.seconds.toFixed(1)} s`,
    stats.toolCalls > 0
      ? `${stats.toolCalls} tool call${stats.toolCalls === 1 ? "" : "s"}${stats.failedToolCalls ? `, ${stats.failedToolCalls} failed` : ""}`
      : null,
    stats.cancelled ? "Stopped" : null,
  ].filter(Boolean) as string[];
  return (
    <Box sx={{ display: "flex", gap: 1.25, alignItems: "center", fontVariantNumeric: "tabular-nums" }}>
      {faster && (
        <Typography
          sx={{
            fontSize: 12,
            fontWeight: 600,
            px: 0.75,
            borderRadius: "4px",
            color: "var(--oh-green)",
            bgcolor: "color-mix(in srgb, var(--oh-green) 14%, transparent)",
          }}
        >
          Fastest
        </Typography>
      )}
      {faster && prompt && onSaveProbe && (
        <Box
          component="button"
          type="button"
          onClick={() => onSaveProbe(prompt)}
          sx={{
            border: 0,
            p: 0,
            bgcolor: "transparent",
            color: "var(--oh-accent)",
            cursor: "pointer",
            font: "inherit",
            fontSize: 12,
            fontWeight: 600,
          }}
        >
          Save as a probe
        </Box>
      )}
      {parts.map((p) => (
        <Typography key={p} sx={{ fontSize: 12, color: "var(--oh-label-2)" }}>
          {p}
        </Typography>
      ))}
    </Box>
  );
}

function lastReady(messages: Message[]): Message | null {
  for (let index = messages.length - 1; index >= 0; index -= 1) {
    const message = messages[index];
    if (message.role === "assistant" && message.tokens?.status === "ready" && message.tokens.tokens.length > 0) {
      return message;
    }
  }
  return null;
}

function divergenceFor(
  runs: { messages: Message[] }[],
  names: string[],
  index: number,
): { messageId: string; index: number; label: string } | null {
  const mine = lastReady(runs[index]?.messages ?? []);
  const otherIndex = index === 0 ? 1 : 0;
  const other = lastReady(runs[otherIndex]?.messages ?? []);
  if (!mine?.tokens || !other?.tokens) return null;
  const left = index === 0 ? mine.tokens.tokens : other.tokens.tokens;
  const right = index === 0 ? other.tokens.tokens : mine.tokens.tokens;
  const hit = firstDivergence(left, right);
  const mark = divergenceFrom(hit, modelName(names[index === 0 ? 0 : otherIndex] ?? ""), modelName(names[index === 0 ? otherIndex : index] ?? ""));
  if (!mark) return null;
  return { messageId: mine.id, index: mark.index, label: mark.label };
}

function Pane({
  run,
  model,
  models,
  onModel,
  locked,
  faster,
  mark,
  index,
  prompt,
  onSaveProbe,
  divergence,
}: {
  run: ReturnType<typeof useAgentRun>;
  model: string;
  models: ModelEntry[];
  onModel: (m: string) => void;
  locked: boolean;
  faster: boolean;
  mark: ModelMark;
  index: number;
  prompt: string | null;
  onSaveProbe?: (prompt: string) => void;
  divergence?: { messageId: string; index: number; label: string } | null;
}) {
  const scroll = useStickToBottom<HTMLDivElement>([run.messages, run.streamingText, run.awaiting]);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);

  return (
    <Box sx={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column" }}>
      <Box sx={{ px: 2, height: 44, display: "flex", alignItems: "center", gap: 1.5, flexShrink: 0 }}>
        <MarkGlyph mark={mark} />
        <Typography sx={{ fontSize: 13, fontWeight: 600, color: "var(--oh-label-2)" }}>{index + 1}</Typography>
        <ModelPill
          model={model}
          models={models}
          busy={!!run.streamingText}
          rate={run.liveRate}
          live={run.liveRate !== null}
          context={run.context}
          onClick={(el) => !locked && !run.busy && setAnchor(el)}
        />
        <SamplingChip model={model} disabled={run.busy} />
        <Box sx={{ flex: 1 }} />
        <Stats stats={run.stats} faster={faster} prompt={prompt} onSaveProbe={onSaveProbe} />
      </Box>
      <Box ref={scroll.ref} sx={{ flex: 1, overflowY: "auto", px: 2.5, pt: 1, pb: 2 }}>
        {run.messages.length === 0 && !run.busy && (
          <Typography sx={{ mt: 6, textAlign: "center", fontSize: 15, color: "var(--oh-label-2)" }}>
            {model ? `${modelName(model)} answers here` : "Choose a model"}
          </Typography>
        )}
        <MessageList
          messages={run.messages}
          streamingText={run.streamingText}
          streamingThink={run.streamingThink}
          streamingModel={run.stepModel ?? model}
          streamingRoute={run.stepRoute}
          showStreamingModel={run.stepLive}
          awaiting={run.awaiting}
          approvalHints={run.approvalHints}
          notices={run.notices}
          error={run.error}
          turnEdits={run.turnEdits}
          onDismissError={() => run.setError(null)}
          onDecide={run.decide}
          onRevert={run.revert}
          divergence={divergence}
        />
      </Box>
      <ModelMenu
        anchor={anchor}
        models={models}
        value={model}
        onClose={() => setAnchor(null)}
        onPick={onModel}
        onRefresh={() => {}}
      />
    </Box>
  );
}

/** Sends one prompt to two, three, or four models and shows specs beside the replies. */
export function CompareView(props: Props) {
  if (props.preview) return <CompareStatic preview={props.preview} />;
  return <CompareLive {...props} />;
}

function CompareLive({
  group,
  models,
  workspace,
  profileId,
  profileName,
  initialUseTools,
  onChooseWorkspace,
  onCreated,
  onActivity,
  libraryIds = [],
  seedPanes,
  active = true,
  seedPrompt = null,
  onSaveProbe,
}: Props) {
  const initialCount = Math.min(4, Math.max(2, group?.length ?? 2));
  const [count, setCount] = useState(initialCount);
  const [ids, setIds] = useState<(string | null)[]>(() => {
    const next = [null, null, null, null] as (string | null)[];
    group?.slice(0, 4).forEach((g, i) => {
      next[i] = g.id;
    });
    return next;
  });
  // The cloud is never a default. It has to be picked.
  const home = models.filter((m) => m.place !== "cloud");
  const [pick, setPick] = useState<string[]>(() => {
    const next = ["", "", "", ""];
    for (let i = 0; i < 4; i += 1) {
      next[i] = normalizeModelKey(group?.[i]?.model ?? home[i]?.key ?? firstAtHome(models));
    }
    return next;
  });
  const [useTools, setUseTools] = useState(initialUseTools);
  const [draft, setDraft] = useState("");
  const [rows, setRows] = useState<SpecRow[]>([]);
  const [fingerprints, setFingerprints] = useState<Fingerprint[]>([]);
  const [specsOpen, setSpecsOpen] = useState(true);
  const [differencesOnly, setDifferencesOnly] = useState(false);
  const [focused, setFocused] = useState(0);
  const [showAll, setShowAll] = useState(false);
  const [sentPrompt, setSentPrompt] = useState<string | null>(null);
  const run0 = useAgentRun(ids[0] ?? null);
  const run1 = useAgentRun(ids[1] ?? null);
  const run2 = useAgentRun(ids[2] ?? null);
  const run3 = useAgentRun(ids[3] ?? null);
  const runs = [run0, run1, run2, run3];
  const busy = runs.slice(0, count).some((run) => run.busy);
  const locked = ids[0] !== null;

  useEffect(() => {
    if (group?.length && group.every((g) => ids.includes(g.id))) return;
    const nextIds = [null, null, null, null] as (string | null)[];
    group?.slice(0, 4).forEach((g, i) => {
      nextIds[i] = g.id;
    });
    setIds(nextIds);
    if (group?.length) {
      setCount(Math.min(4, Math.max(2, group.length)));
      setPick((cur) => cur.map((value, i) => normalizeModelKey(group[i]?.model ?? value)));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [group]);

  useEffect(() => {
    if (locked || !models.length) return;
    setPick((cur) => cur.map((value, i) => value || home[i]?.key || firstAtHome(models)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [models, locked]);

  useEffect(() => {
    if (seedPrompt) setDraft(seedPrompt);
  }, [seedPrompt]);

  useEffect(() => {
    if (!seedPanes?.token || locked || seedPanes.keys.length === 0) return;
    setPick((cur) => cur.map((value, i) => (seedPanes.keys[i] ? normalizeModelKey(seedPanes.keys[i]) : value)));
    setCount((cur) => Math.max(cur, Math.min(4, seedPanes.keys.length)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [seedPanes?.token]);

  const chosen = pick.slice(0, count);
  const specIds = [...new Set([...libraryIds, ...chosen.filter(Boolean)])].slice(0, 4);

  useEffect(() => {
    if (specIds.length < 2) {
      setRows([]);
      return;
    }
    let cancel = false;
    api
      .compareSpecs(specIds)
      .then((next) => {
        if (!cancel) setRows(next);
      })
      .catch(() => {});
    return () => {
      cancel = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [specIds.join("|")]);

  useEffect(() => {
    const ids = chosen.filter((id): id is string => !!id);
    if (ids.length < 2) {
      setFingerprints([]);
      return;
    }
    let cancel = false;
    Promise.all(ids.map((id) => api.modelFingerprint(id).catch(() => null)))
      .then((next) => {
        if (!cancel) setFingerprints(next.filter((item): item is Fingerprint => item != null));
      })
      .catch(() => {});
    return () => {
      cancel = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [chosen.join("|")]);

  const send = async () => {
    const content = draft.trim();
    if (!content || busy || chosen.some((m) => !m)) return;
    setSentPrompt(content);
    setDraft("");
    if (!locked) {
      const convs = await api.createComparison(chosen, workspace, profileId);
      const nextIds = [null, null, null, null] as (string | null)[];
      convs.forEach((c, i) => {
        nextIds[i] = c.id;
      });
      setIds(nextIds);
      onCreated(convs);
      // Each pane runs independently: one model failing (not pulled, server
      // error, etc.) doesn't stop the others from finishing.
      await Promise.allSettled(
        convs.map((c, i) => runs[i].send(chosen[i], content, useTools, c.id)),
      );
    } else {
      await Promise.allSettled(
        chosen.map((m, i) => runs[i].send(m, content, useTools)),
      );
    }
    onActivity();
  };

  const finished = runs
    .slice(0, count)
    .map((run) => run.stats)
    .filter((stats): stats is RunStats => !!stats && !busy);
  const best = finished.length === count ? Math.min(...finished.map((stats) => stats.seconds)) : null;

  const marks = marksInOrder(chosen);
  const crowded = count > 2;
  const visible = crowded && !showAll ? [focused] : chosen.map((_, index) => index);

  return (
    <ScreenFrame title="Compare" active={active} layout="workspace">
      {/* The fingerprint and specs can be taller than a short window, so they
          scroll together with the panes; the composer stays pinned below. */}
      <Box data-testid="compare-scroll" sx={COMPARE_SCROLL_SX}>
        <Box sx={{ px: 5, maxWidth: 1040, width: "100%", mx: "auto", pb: 1, flexShrink: 0 }}>
          <Box sx={{ display: "flex", gap: 1, alignItems: "center" }}>
            <Button variant="text" onClick={() => setSpecsOpen((v) => !v)} aria-expanded={specsOpen}>
              {specsOpen ? "Hide" : "Show"} specifications
            </Button>
            <Button variant="text" aria-pressed={differencesOnly} onClick={() => setDifferencesOnly((v) => !v)}>
              Differences only
            </Button>
            {crowded && (
              <Button variant="text" onClick={() => setShowAll((v) => !v)}>
                {showAll ? "Focus one" : "Show all"}
              </Button>
            )}
          </Box>
          {fingerprints.length > 0 && (
            <Box sx={{ mb: 1.5 }}>
              <RadarChart fingerprints={fingerprints.slice(0, 4)} heading="Fingerprint" />
            </Box>
          )}
          {specsOpen && (
            <SpecTable
              rows={differencesOnly ? rows.filter((row) => row.differs) : rows}
              names={specIds.map((id) => modelName(id))}
              marks={specIds.map((id, index) => marks[Math.max(0, chosen.indexOf(id))] ?? marks[index % marks.length])}
            />
          )}
        </Box>
        {crowded && !showAll && (
          <Box sx={{ display: "flex", gap: 0.75, px: 2, pb: 1, flexShrink: 0 }} role="tablist" aria-label="Reply panes">
            {chosen.map((model, index) => (
              <Box
                key={ids[index] ?? `tab-${index}`}
                component="button"
                type="button"
                role="tab"
                aria-selected={focused === index}
                onClick={() => setFocused(index)}
                sx={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 0.6,
                  border: 0,
                  cursor: "pointer",
                  font: "inherit",
                  fontSize: 13,
                  fontWeight: 600,
                  px: 1,
                  py: 0.45,
                  borderRadius: "999px",
                  color: "var(--oh-label)",
                  bgcolor: focused === index ? "var(--oh-accent-soft)" : "var(--oh-fill)",
                }}
              >
                <MarkGlyph mark={marks[index]} />
                {index + 1}. {modelName(model)}
              </Box>
            ))}
          </Box>
        )}
        <Box sx={{ ...COMPARE_PANES_SX, overflowX: crowded && showAll ? "auto" : "hidden" }}>
          {visible.map((index, position) => (
            <Box
              key={ids[index] ?? `slot-${index}`}
              sx={{ display: "flex", flex: 1, minWidth: crowded && showAll ? 320 : 0 }}
            >
              {position > 0 && <Box sx={{ width: "0.5px", bgcolor: "var(--oh-separator)" }} />}
              <Pane
                run={runs[index]}
                model={chosen[index]}
                models={models}
                onModel={(next) => setPick((cur) => cur.map((value, i) => (i === index ? next : value)))}
                locked={locked}
                faster={best !== null && runs[index].stats?.seconds === best}
                mark={marks[index]}
                index={index}
                prompt={sentPrompt}
                onSaveProbe={onSaveProbe}
                divergence={divergenceFor(runs, chosen, index)}
              />
            </Box>
          ))}
        </Box>
      </Box>
      <Composer
        value={draft}
        onChange={setDraft}
        onSend={send}
        onStop={() => runs.slice(0, count).forEach((run) => run.stop())}
        busy={busy}
        disabled={chosen.some((m) => !m)}
        placeholder={count === 2 ? "Send the same message to both models" : `Send the same message to ${count} models`}
        accessories={
          <>
            {!locked && count < 4 && (
              <ComposerChip
                icon={<AddIcon />}
                label="Add model"
                active={false}
                disabled={busy || models.length <= count}
                ariaLabel="Add a model"
                tooltip="Compare up to four models"
                onClick={() => setCount((n) => Math.min(4, n + 1))}
              />
            )}
            <ComposerChip
              icon={<BuildIcon />}
              label="Tools"
              active={useTools}
              disabled={busy}
              ariaLabel="Use tools"
              tooltip={
                workspace
                  ? `File and shell tools use ${workspace}`
                  : "Choose a workspace so file and shell tools have a folder"
              }
              onClick={() => setUseTools((t) => !t)}
            />
            <ComposerChip
              icon={<FolderIcon />}
              label={workspace ? basename(workspace) : "Workspace"}
              active={!!workspace}
              disabled={busy || locked}
              ariaLabel="Workspace folder"
              tooltip={workspace ?? "Choose the folder both models may work in"}
              onClick={onChooseWorkspace}
            />
            {profileName && (
              <ComposerChip
                icon={<PersonIcon />}
                label={profileName}
                active
                disabled
                ariaLabel="Agent profile"
                tooltip="Profile applied to both sides"
              />
            )}
          </>
        }
      />
    </ScreenFrame>
  );
}

function cellRank(value: string, key: string): number | null {
  const fit: Record<string, number> = { fits: 3, tight: 2, "may spill": 1, spill: 1 };
  if (key === "fit") return fit[value.trim().toLowerCase()] ?? null;
  const token = value.trim().replace(/,/g, "");
  const match = token.match(/^(-?\d+(?:\.\d+)?)\s*([kmgt]?i?b)?$/i);
  if (!match) return null;
  let number = Number(match[1]);
  const suffix = (match[2] ?? "").toLowerCase();
  if (suffix.startsWith("t")) number *= 1e12;
  else if (suffix.startsWith("g") || suffix === "b") number *= 1e9;
  else if (suffix.startsWith("m")) number *= 1e6;
  else if (suffix.startsWith("k")) number *= 1e3;
  return Number.isFinite(number) ? number : null;
}

export function SpecTable({ rows, names, marks }: { rows: SpecRow[]; names: string[]; marks?: ModelMark[] }) {
  const identity = marks ?? marksInOrder(names);
  if (rows.length === 0) {
    return (
      <Typography sx={{ fontSize: 13, color: "var(--oh-label-2)", px: 0.5, pb: 1 }}>
        Specifications appear once two models are selected.
      </Typography>
    );
  }
  return (
    <Box sx={{ overflowX: "auto", maxHeight: 220, mb: 0.5 }}>
      <Box
        component="table"
        sx={{ width: "100%", borderCollapse: "collapse", fontSize: 13, "& td, & th": { textAlign: "left", py: 0.55, pr: 1.5, fontWeight: 400 } }}
      >
        <Box component="thead">
          <Box component="tr">
            <Box component="th" sx={{ color: "var(--oh-label-2)", fontWeight: 600 }} />
            {names.map((name, index) => (
              <Box component="th" key={`${name}-${index}`} sx={{ fontWeight: 600 }}>
                <Box sx={{ display: "inline-flex", alignItems: "center", gap: 0.6 }}>
                  {identity[index] && <MarkGlyph mark={identity[index]} />}
                  {index + 1}. {name}
                </Box>
              </Box>
            ))}
          </Box>
        </Box>
        <Box component="tbody">
          {rows.map((row) => {
            const ranks = row.values.map((value) => cellRank(value, row.key));
            const known = ranks.filter((rank): rank is number => rank != null);
            const best = known.length >= 2 ? Math.max(...known) : null;
            return (
              <Box
                component="tr"
                key={row.key}
                sx={{ bgcolor: row.differs ? "color-mix(in srgb, var(--oh-accent) 8%, transparent)" : "transparent" }}
              >
                <Box component="td" sx={{ color: "var(--oh-label-2)" }}>
                  {row.label}
                </Box>
                {row.values.map((value, index) => {
                  const larger = best != null && ranks[index] === best && known.some((rank) => rank !== best);
                  return (
                    <Box component="td" key={`${row.key}-${index}`} sx={{ fontVariantNumeric: "tabular-nums" }}>
                      <Box sx={{ display: "inline-flex", alignItems: "center", gap: 0.4 }}>
                        {value}
                        {larger && <ArrowUpwardIcon sx={{ fontSize: 15, color: "var(--oh-label-2)" }} aria-label="Larger" />}
                      </Box>
                    </Box>
                  );
                })}
              </Box>
            );
          })}
        </Box>
      </Box>
    </Box>
  );
}

/** Fingerprint, specs and reply panes scroll as one column above the composer. */
const COMPARE_SCROLL_SX = { flex: 1, minHeight: 0, overflowY: "auto", display: "flex", flexDirection: "column" } as const;
/**
 * The reply panes fill the space left over, but never get shorter than this,
 * so a tall fingerprint pushes them down instead of squeezing them away. The
 * explicit basis and min-height keep long replies scrolling inside each pane.
 */
const COMPARE_PANES_SX = { display: "flex", flex: "1 0 440px", minHeight: 440 } as const;

function CompareStatic({ preview }: { preview: { names: string[]; rows: SpecRow[]; replies: string[]; fingerprints?: Fingerprint[] } }) {
  const marks = marksInOrder(preview.names);
  return (
    <ScreenFrame title="Compare" layout="workspace">
      <Box data-testid="compare-scroll" sx={COMPARE_SCROLL_SX}>
        <Box sx={{ px: 5, maxWidth: 1040, width: "100%", mx: "auto", flexShrink: 0 }}>
          {preview.fingerprints && preview.fingerprints.length > 0 && (
            <Box sx={{ mb: 2 }}>
              <RadarChart fingerprints={preview.fingerprints} />
            </Box>
          )}
          <SpecTable rows={preview.rows} names={preview.names} marks={marks} />
        </Box>
        <Box sx={{ ...COMPARE_PANES_SX, overflowX: preview.replies.length > 2 ? "auto" : "hidden", borderTop: "0.5px solid var(--oh-separator)" }}>
          {preview.replies.map((reply, index) => (
            <Box
              key={preview.names[index]}
              sx={{
                flex: "1 0 280px",
                minWidth: preview.replies.length > 2 ? 280 : 0,
                p: 2.5,
                borderLeft: index ? "0.5px solid var(--oh-separator)" : "none",
              }}
            >
              <Box sx={{ display: "flex", alignItems: "center", gap: 0.75, mb: 1 }}>
                <MarkGlyph mark={marks[index]} />
                <Typography sx={{ fontSize: 15, fontWeight: 600 }}>
                  {index + 1}. {preview.names[index]}
                </Typography>
                {index === 0 && (
                  <Typography sx={{ fontSize: 12, fontWeight: 600, color: "var(--oh-green)", ml: 0.5 }}>Fastest</Typography>
                )}
              </Box>
              <Typography sx={{ fontSize: 16, lineHeight: 1.5, whiteSpace: "pre-wrap" }}>{reply}</Typography>
            </Box>
          ))}
        </Box>
      </Box>
    </ScreenFrame>
  );
}
