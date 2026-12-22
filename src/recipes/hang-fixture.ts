import { SAMPLE_MAP, SAMPLE_METER, SAMPLE_RUN_VIEW } from "./fixture";
import { INTERRUPTED_STEP, type RecipeRunView } from "./types";
import type { Message } from "../api";

const at = "2026-12-22T15:23:21Z";

function msg(id: string, role: Message["role"], extra: Partial<Message> = {}): Message {
  return {
    id,
    conversationId: "poetry-hang",
    role,
    content: "",
    model: role === "assistant" ? "ollama::qwen4:latest" : null,
    createdAt: at,
    toolCalls: null,
    toolCallId: null,
    toolName: null,
    toolOk: null,
    ...extra,
  };
}

/** Synthetic stand-in for the hung Poetry Assistant thread. No real poem text. */
export function hungPoetryMessages(recovered = true): Message[] {
  const out: Message[] = [msg("u0", "user", { content: "Please help me shape a short poem." })];
  for (let i = 0; i < 40; i++) {
    const id = `scan${i}`;
    out.push(
      msg(`a-scan-${i}`, "assistant", {
        content: i === 0 ? "Scanning the meter." : "",
        toolCalls: [{ id, name: "analyze_meter", arguments: { lines: ["A short synthetic line"] } }],
      }),
      msg(`t-scan-${i}`, "tool", {
        toolCallId: id,
        toolName: "analyze_meter",
        toolOk: true,
        content: "The strip shows how the line sits.",
      }),
    );
  }
  out.push(
    msg("a-skill", "assistant", {
      toolCalls: [{ id: "skill1", name: "load_skill", arguments: { name: "arc-shaping" } }],
    }),
    msg("t-skill", "tool", {
      toolCallId: "skill1",
      toolName: "load_skill",
      toolOk: true,
      content: `# Arc shaping\n${"Keep the feeling, change the order. ".repeat(400)}`,
    }),
    msg("a-limit", "assistant", {
      content: "[Output-limit response discarded. No pending tool calls were executed.]",
    }),
    msg("a-empty", "assistant", { content: "" }),
    msg("a-intent", "assistant", {
      toolCalls: [{ id: "intent1", name: "set_poem_intent", arguments: { recipient: "a friend", takeaway: "keep the words" } }],
    }),
    msg("t-intent", "tool", {
      toolCallId: "intent1",
      toolName: "set_poem_intent",
      toolOk: true,
      content: "Saved the poem's intent.",
    }),
    msg("u-approve", "user", {
      content: "All four look good — go ahead and apply them, then show me the full revised poem",
    }),
    msg("a-apply", "assistant", {
      content: "Applying all four approved edits to the stanza map now.",
      toolCalls: [
        {
          id: "apply0",
          name: "apply_edit",
          arguments: {
            index: 0,
            text: "Line one of the revision\nLine two of the revision\nLine three of the revision\nLine four of the revision",
          },
        },
      ],
    }),
  );
  if (recovered) {
    out.push(
      msg("t-apply", "tool", {
        toolCallId: "apply0",
        toolName: "apply_edit",
        toolOk: false,
        content: INTERRUPTED_STEP,
      }),
    );
  }
  return out;
}

const LOOP_LINES = SAMPLE_METER.lines.map((line) => line.text);

/** Synthetic stand-in for a meter scan that would not stop. No real poem. */
export function loopPoetryMessages(): Message[] {
  const out: Message[] = [
    msg("u0", "user", { content: "Just write me a rhymed poem, you pick the style" }),
  ];
  for (let i = 0; i < 12; i++) {
    const id = `scan${i}`;
    out.push(
      msg(`a-scan-${i}`, "assistant", {
        toolCalls: [{ id, name: "analyze_meter", arguments: { lines: LOOP_LINES } }],
      }),
      msg(`t-scan-${i}`, "tool", {
        toolCallId: id,
        toolName: "analyze_meter",
        toolOk: true,
        content: "Some lines sit off the pattern. The strip marks them.",
      }),
    );
  }
  return out;
}

export const LOOP_STOP_NOTICE =
  "I stopped checking the rhythm so this would not keep going. The best draft is on the work surface. You can keep this version, ask for a rewrite, or change the form.";

export function loopView(): RecipeRunView {
  return {
    ...SAMPLE_RUN_VIEW,
    run: {
      ...SAMPLE_RUN_VIEW.run,
      conversationId: "poetry-loop",
      title: "Poem for a quiet harbor",
      mode: "full",
      currentStage: "form",
      status: "in_progress",
      params: { entry_mode: "new_idea", form_preset: "common_meter" },
      model: "ollama::qwen4:latest",
      updatedAt: at,
    },
    pendingEdit: { edits: [] },
    artifacts: [
      {
        id: "loop-intent",
        runId: SAMPLE_RUN_VIEW.run.id,
        stageId: "intent",
        artifactKey: "PoemIntent",
        payload: { recipient: "a friend", takeaway: "keep the quiet" },
        version: 1,
        updatedAt: at,
      },
      {
        id: "loop-draft",
        runId: SAMPLE_RUN_VIEW.run.id,
        stageId: "form",
        artifactKey: "DraftScan",
        payload: { form: "common_meter", lines: LOOP_LINES, meter_report: SAMPLE_METER },
        version: 1,
        updatedAt: at,
      },
    ],
  };
}

export function hungView(): RecipeRunView {
  return {
    ...SAMPLE_RUN_VIEW,
    run: {
      ...SAMPLE_RUN_VIEW.run,
      conversationId: "poetry-hang",
      title: "Poetry recipe explanation",
      mode: "full",
      currentStage: "arc_shaping",
      status: "waiting_approval",
      params: { entry_mode: "new_idea", form_preset: "common_meter" },
      model: "ollama::qwen4:latest",
      updatedAt: at,
    },
    pendingEdit: {
      edits: [
        {
          action: "rewrite",
          target_stanza_index: 0,
          proposed_text: "A quieter opening line\nStill holds the turning tide\nI kept the words I could not say\nAnd walked the road beside",
          rationale: "Open more quietly.",
          meter_report: SAMPLE_METER,
        },
        {
          action: "reword_opening",
          target_stanza_index: 1,
          proposed_text: "A cup still waits beside the stair\nThe tea gone cold and still\nI learned the shape of missing there\nAnd named it as I will",
          rationale: "Open on the object.",
          meter_report: SAMPLE_METER,
        },
        {
          action: "vary_refrain",
          target_stanza_index: 0,
          proposed_text: "The morning light across the bay\nStill holds the turning tide\nI kept the words I could not say\nAnd walked the road beside",
          rationale: "Keep the refrain close.",
          meter_report: SAMPLE_METER,
        },
        { action: "cut", target_stanza_index: 1, rationale: "The second stanza repeats the first." },
      ],
    },
    artifacts: SAMPLE_RUN_VIEW.artifacts.map((a) => (a.artifactKey === "StanzaMap" ? { ...a, payload: SAMPLE_MAP } : a)),
  };
}
