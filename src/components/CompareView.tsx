import { useEffect, useState } from "react";
import { Box, Button, Typography } from "@mui/material";
import BuildIcon from "@mui/icons-material/HandymanOutlined";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import PersonIcon from "@mui/icons-material/PersonOutlineRounded";
import { api, modelName, normalizeModelKey, type Conversation, type ModelEntry, type SpecRow } from "../api";
import { SamplingChip } from "./ModelPill";
import { useAgentRun, type RunStats } from "../useAgentRun";
import { useStickToBottom } from "../useStickToBottom";
import { MessageList } from "./MessageList";
import { Composer, ComposerChip } from "./Composer";
import { ModelMenu, ModelPill } from "./ModelPill";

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
  preview?: { names: string[]; rows: SpecRow[]; replies: string[] };
}

function basename(path: string): string {
  return path.split("/").filter(Boolean).pop() ?? path;
}

function Stats({ stats, faster }: { stats: RunStats | null; faster: boolean }) {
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
            fontSize: 11,
            fontWeight: 600,
            px: 0.75,
            borderRadius: "4px",
            color: "var(--oh-green)",
            bgcolor: "color-mix(in srgb, var(--oh-green) 14%, transparent)",
          }}
        >
          Finished first
        </Typography>
      )}
      {parts.map((p) => (
        <Typography key={p} sx={{ fontSize: 11, color: "var(--oh-label-2)" }}>
          {p}
        </Typography>
      ))}
    </Box>
  );
}

function Pane({
  run,
  model,
  models,
  onModel,
  locked,
  faster,
}: {
  run: ReturnType<typeof useAgentRun>;
  model: string;
  models: ModelEntry[];
  onModel: (m: string) => void;
  locked: boolean;
  faster: boolean;
}) {
  const scroll = useStickToBottom<HTMLDivElement>([run.messages, run.streamingText, run.awaiting]);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);

  return (
    <Box sx={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column" }}>
      <Box sx={{ px: 2, height: 44, display: "flex", alignItems: "center", gap: 1.5, flexShrink: 0 }}>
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
        <Stats stats={run.stats} faster={faster} />
      </Box>
      <Box ref={scroll.ref} sx={{ flex: 1, overflowY: "auto", px: 2.5, pt: 1, pb: 2 }}>
        {run.messages.length === 0 && !run.busy && (
          <Typography sx={{ mt: 6, textAlign: "center", fontSize: 13, color: "var(--oh-label-3)" }}>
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
          notices={run.notices}
          error={run.error}
          turnEdits={run.turnEdits}
          onDismissError={() => run.setError(null)}
          onDecide={run.decide}
          onRevert={run.revert}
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
  const [pick, setPick] = useState<string[]>(() => {
    const next = ["", "", "", ""];
    for (let i = 0; i < 4; i += 1) {
      next[i] = normalizeModelKey(group?.[i]?.model ?? models[i]?.key ?? models[0]?.key ?? "");
    }
    return next;
  });
  const [useTools, setUseTools] = useState(initialUseTools);
  const [draft, setDraft] = useState("");
  const [rows, setRows] = useState<SpecRow[]>([]);
  const [specsOpen, setSpecsOpen] = useState(true);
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
    setPick((cur) => cur.map((value, i) => value || models[i]?.key || models[0].key));
  }, [models, locked]);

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

  const send = async () => {
    const content = draft.trim();
    if (!content || busy || chosen.some((m) => !m)) return;
    setDraft("");
    if (!locked) {
      const convs = await api.createComparison(chosen, workspace, profileId);
      const nextIds = [null, null, null, null] as (string | null)[];
      convs.forEach((c, i) => {
        nextIds[i] = c.id;
      });
      setIds(nextIds);
      onCreated(convs);
      await Promise.all(convs.map((c, i) => runs[i].send(chosen[i], content, useTools, c.id)));
    } else {
      await Promise.all(chosen.map((m, i) => runs[i].send(m, content, useTools)));
    }
    onActivity();
  };

  const finished = runs
    .slice(0, count)
    .map((run) => run.stats)
    .filter((stats): stats is RunStats => !!stats && !busy);
  const best = finished.length === count ? Math.min(...finished.map((stats) => stats.seconds)) : null;

  return (
    <Box sx={{ flex: 1, display: "flex", flexDirection: "column", minWidth: 0, minHeight: 0 }}>
      <Box sx={{ px: 2, pt: 1.25, pb: 0.5, flexShrink: 0 }}>
        <Button variant="text" onClick={() => setSpecsOpen((v) => !v)} aria-expanded={specsOpen}>
          {specsOpen ? "Hide" : "Show"} specifications
        </Button>
        {specsOpen && <SpecTable rows={rows} names={specIds.map((id) => modelName(id))} />}
      </Box>
      <Box sx={{ display: "flex", flex: 1, minHeight: 0 }}>
        {chosen.map((model, index) => (
          <Box key={ids[index] ?? `slot-${index}`} sx={{ display: "flex", flex: 1, minWidth: 0 }}>
            {index > 0 && <Box sx={{ width: "0.5px", bgcolor: "var(--oh-separator)" }} />}
            <Pane
              run={runs[index]}
              model={model}
              models={models}
              onModel={(next) => setPick((cur) => cur.map((value, i) => (i === index ? next : value)))}
              locked={locked}
              faster={best !== null && runs[index].stats?.seconds === best}
            />
          </Box>
        ))}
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
                icon={<PersonIcon />}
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
    </Box>
  );
}

export function SpecTable({ rows, names }: { rows: SpecRow[]; names: string[] }) {
  if (rows.length === 0) {
    return (
      <Typography sx={{ fontSize: 12, color: "var(--oh-label-3)", px: 0.5, pb: 1 }}>
        Specifications appear once two models are selected.
      </Typography>
    );
  }
  return (
    <Box sx={{ overflowX: "auto", maxHeight: 196, mb: 0.5 }}>
      <Box
        component="table"
        sx={{ width: "100%", borderCollapse: "collapse", fontSize: 12, "& td, & th": { textAlign: "left", py: 0.55, pr: 1.5, fontWeight: 400 } }}
      >
        <Box component="thead">
          <Box component="tr">
            <Box component="th" sx={{ color: "var(--oh-label-3)", fontWeight: 600 }} />
            {names.map((name) => (
              <Box component="th" key={name} sx={{ fontWeight: 600 }}>
                {name}
              </Box>
            ))}
          </Box>
        </Box>
        <Box component="tbody">
          {rows.map((row) => (
            <Box
              component="tr"
              key={row.key}
              sx={{ bgcolor: row.differs ? "color-mix(in srgb, var(--oh-accent) 8%, transparent)" : "transparent" }}
            >
              <Box component="td" sx={{ color: "var(--oh-label-2)" }}>
                {row.label}
              </Box>
              {row.values.map((value, index) => (
                <Box component="td" key={`${row.key}-${index}`} sx={{ fontVariantNumeric: "tabular-nums" }}>
                  {value}
                </Box>
              ))}
            </Box>
          ))}
        </Box>
      </Box>
    </Box>
  );
}

function CompareStatic({ preview }: { preview: { names: string[]; rows: SpecRow[]; replies: string[] } }) {
  return (
    <Box sx={{ flex: 1, display: "flex", flexDirection: "column", minHeight: 0, minWidth: 0 }}>
      <Box sx={{ px: 3, pt: 2 }}>
        <Typography sx={{ fontFamily: "var(--oh-font-display)", fontSize: 28, fontWeight: 600, letterSpacing: "-0.02em" }}>
          Compare
        </Typography>
        <Typography sx={{ fontSize: 14, color: "var(--oh-label-2)", mb: 1.5 }}>
          Differences are highlighted. The same prompt streams under the table.
        </Typography>
        <SpecTable rows={preview.rows} names={preview.names} />
      </Box>
      <Box sx={{ display: "flex", flex: 1, minHeight: 0, borderTop: "0.5px solid var(--oh-separator)" }}>
        {preview.replies.map((reply, index) => (
          <Box key={preview.names[index]} sx={{ flex: 1, minWidth: 0, p: 2.5, borderLeft: index ? "0.5px solid var(--oh-separator)" : "none" }}>
            <Typography sx={{ fontSize: 13, fontWeight: 600, mb: 1 }}>{preview.names[index]}</Typography>
            <Typography sx={{ fontSize: 14, lineHeight: 1.5, whiteSpace: "pre-wrap" }}>{reply}</Typography>
          </Box>
        ))}
      </Box>
    </Box>
  );
}
