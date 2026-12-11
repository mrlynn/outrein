import { useEffect, useState } from "react";
import { Box, Typography } from "@mui/material";
import BuildIcon from "@mui/icons-material/HandymanOutlined";
import FolderIcon from "@mui/icons-material/FolderOutlined";
import PersonIcon from "@mui/icons-material/PersonOutlineRounded";
import { api, modelName, normalizeModelKey, type Conversation, type ModelEntry } from "../api";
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

/** Sends each prompt to two models at once and shows the replies side by side. */
export function CompareView({
  group,
  models,
  workspace,
  profileId,
  profileName,
  initialUseTools,
  onChooseWorkspace,
  onCreated,
  onActivity,
}: Props) {
  const [ids, setIds] = useState<[string | null, string | null]>([group?.[0]?.id ?? null, group?.[1]?.id ?? null]);
  const [pick, setPick] = useState<[string, string]>([
    normalizeModelKey(group?.[0]?.model ?? models[0]?.key ?? ""),
    normalizeModelKey(group?.[1]?.model ?? models[1]?.key ?? models[0]?.key ?? ""),
  ]);
  const [useTools, setUseTools] = useState(initialUseTools);
  const [draft, setDraft] = useState("");
  const left = useAgentRun(ids[0]);
  const right = useAgentRun(ids[1]);
  const busy = left.busy || right.busy;
  const locked = ids[0] !== null;

  useEffect(() => {
    // The comparison we just created comes back as `group`; nothing to reset then.
    if (group?.length && group.every((g) => ids.includes(g.id))) return;
    setIds([group?.[0]?.id ?? null, group?.[1]?.id ?? null]);
    if (group?.length) {
      setPick([normalizeModelKey(group[0].model ?? ""), normalizeModelKey(group[1]?.model ?? "")]);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [group]);

  // Models list may arrive after this view opens.
  useEffect(() => {
    if (locked || !models.length) return;
    setPick(([a, b]) => [a || models[0].key, b || (models[1] ?? models[0]).key]);
  }, [models, locked]);

  const send = async () => {
    const content = draft.trim();
    if (!content || busy || !pick[0] || !pick[1]) return;
    setDraft("");
    if (!locked) {
      const convs = await api.createComparison([pick[0], pick[1]], workspace, profileId);
      setIds([convs[0].id, convs[1].id]);
      onCreated(convs);
      await Promise.all([
        left.send(pick[0], content, useTools, convs[0].id),
        right.send(pick[1], content, useTools, convs[1].id),
      ]);
    } else {
      await Promise.all([left.send(pick[0], content, useTools), right.send(pick[1], content, useTools)]);
    }
    onActivity();
  };

  const stop = () => {
    left.stop();
    right.stop();
  };

  const both = left.stats && right.stats && !busy;
  const leftFaster = !!both && left.stats!.seconds < right.stats!.seconds;
  const rightFaster = !!both && right.stats!.seconds < left.stats!.seconds;

  return (
    <Box sx={{ flex: 1, display: "flex", flexDirection: "column", minWidth: 0, minHeight: 0 }}>
      <Box sx={{ display: "flex", flex: 1, minHeight: 0 }}>
        <Pane run={left} model={pick[0]} models={models} onModel={(m) => setPick([m, pick[1]])} locked={locked} faster={leftFaster} />
        <Box sx={{ width: "0.5px", bgcolor: "var(--oh-separator)" }} />
        <Pane run={right} model={pick[1]} models={models} onModel={(m) => setPick([pick[0], m])} locked={locked} faster={rightFaster} />
      </Box>
      <Composer
        value={draft}
        onChange={setDraft}
        onSend={send}
        onStop={stop}
        busy={busy}
        disabled={!pick[0] || !pick[1]}
        placeholder="Send the same message to both models"
        accessories={
          <>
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
