import type { MeterReport, RecipeInfo, RecipeRun, RecipeRunView, StanzaMap } from "./types";

const line = (text: string, beats: boolean[], status: MeterReport["lines"][0]["status"], hint: string) => ({
  text,
  syllables: beats.length,
  beats,
  status,
  hint,
  oovWords: [] as string[],
  words: [],
});

export const SAMPLE_METER: MeterReport = {
  detectedForm: "common_meter",
  overall: "ok",
  hint: "The lines sit on the beat.",
  rhyme: { scheme: "ABCB", status: "ok", hint: "The line endings follow the rhyme scheme." },
  lines: [
    line("The morning light across the bay", [false, true, false, true, false, true, false, true], "ok", "This line sits on the beat."),
    line("Still holds the turning tide", [true, true, false, true, false, true], "ok", "This line sits on the beat."),
    line("I kept the words I could not say", [true, true, false, true, true, true, true, true], "ok", "This line sits on the beat."),
    line("And walked the road beside", [false, true, false, true, false, true], "ok", "This line sits on the beat."),
  ],
};

export const SAMPLE_METER_STAIR: MeterReport = {
  detectedForm: "free_verse",
  overall: "off",
  hint: "Some lines sit off the pattern. The strip marks them.",
  rhyme: { scheme: "ABCB", status: "off", hint: "The line endings do not follow the rhyme scheme." },
  lines: [
    line("You left a cup beside the stair", [true, true, false, true, false, true, false, true], "ok", "This line sits on the beat."),
    line("The tea gone cold", [false, true, true, true], "off", "This line runs short for the form."),
    line("I learned the shape of missing there beside the glass", [true, true, false, true, true, true, false, true, false, true, false, true], "off", "This line is off the pattern for the form."),
    line("And named the empty chair", [false, true, false, true, false, true], "ok", "This line sits on the beat."),
  ],
};

export const SAMPLE_METER_CLOSE: MeterReport = {
  ...SAMPLE_METER,
  overall: "close",
  hint: "Most lines hold. A few need a small nudge.",
  lines: [
    ...SAMPLE_METER.lines.slice(0, 3),
    line("And walked the road beside today", [false, true, false, true, false, true, false, true], "close", "One extra beat near the end."),
  ],
};

export const SAMPLE_MAP: StanzaMap = {
  movements: [
    { id: "m1", label: "Morning" },
    { id: "m2", label: "The stair" },
  ],
  threads: ["morning", "words left unsaid", "missing"],
  stanzas: [
    {
      index: 0,
      opening_line: "The morning light across the bay",
      full_text: "The morning light across the bay\nStill holds the turning tide\nI kept the words I could not say\nAnd walked the road beside",
      movement_id: "m1",
      what_it_says: "A quiet morning, words held back",
      threads: ["morning", "words left unsaid"],
      meter_report: SAMPLE_METER,
    },
    {
      index: 1,
      opening_line: "You left a cup beside the stair",
      full_text: "You left a cup beside the stair\nThe tea gone cold\nI learned the shape of missing there beside the glass\nAnd named the empty chair",
      movement_id: "m2",
      what_it_says: "Absence named in a small domestic detail",
      threads: ["missing"],
      meter_report: SAMPLE_METER_STAIR,
    },
  ],
};

export const SAMPLE_STAGES: RecipeRunView["stages"] = [
  { id: "intent", label: "Intent", summary: "Name who the poem is for and what it should leave them with.", needs: "Tell me who this poem is for, and the one thing you want them to keep.", action: { label: "Share the idea", kind: "focus" }, chips: ["It is for a friend", "It is for a birthday", "I already know the feeling"], skill: "intent", inputArtifacts: [], outputArtifact: "PoemIntent", approvalGate: false, previewSupported: true },
  { id: "form", label: "Form", summary: "Choose the shape of the poem, or let a suggestion land.", needs: "Choose the shape of the poem, or ask for a suggestion.", action: { label: "Talk about the form", kind: "focus" }, chips: ["Common meter", "Ballad", "Free verse"], skill: "form", inputArtifacts: ["PoemIntent"], outputArtifact: "PoemForm", approvalGate: false, previewSupported: true },
  { id: "stanza_map", label: "Stanza Map", summary: "Lay out each stanza and what it says.", needs: "Read the draft on the work surface. Say what to keep, and what still feels unfinished.", action: { label: "Look at the draft", kind: "focus" }, chips: [], skill: "stanza-map", inputArtifacts: ["PoemIntent", "PoemForm"], outputArtifact: "StanzaMap", approvalGate: false, previewSupported: true },
  { id: "arc_shaping", label: "Arc Shaping", summary: "Review proposed cuts and moves. Nothing changes until you approve.", needs: "Review the edits on the cards. Nothing is applied until you approve.", action: { label: "Review the edits", kind: "review" }, chips: [], skill: "arc-shaping", inputArtifacts: ["PoemIntent", "StanzaMap"], outputArtifact: "ShapedMap", approvalGate: true, previewSupported: false },
  { id: "polish", label: "Polish", summary: "Read the poem once more, then keep it when it feels finished.", needs: "Read the poem once more. Approve this stage when it feels finished.", action: { label: "Read the poem", kind: "focus" }, chips: [], skill: "polish", inputArtifacts: ["ShapedMap"], outputArtifact: "FinalPoem", approvalGate: true, previewSupported: false },
];

export const SAMPLE_RECIPES: RecipeInfo[] = [
  {
    id: "builtin.poetry-assistant",
    name: "Poetry Assistant",
    version: "1.1.0",
    author: "Outrein",
    category: "creative-writing",
    starter: true,
    description: "Write or shape a personal poem through guided stages, with a visual meter strip and a Story Map.",
    summary: "A personal poem, shaped with you.",
    duration: "About an hour",
    icon: "poetry",
    outcome: "A finished poem you can send in Messages or print as a small card.",
    source: "builtin",
    stageCount: 5,
    stages: SAMPLE_STAGES,
    starters: [
      {
        id: "idea",
        label: "Start from an idea",
        promise: "Tell us who it is for and what you want it to leave them with.",
        params: { entry_mode: "new_idea" },
        fields: [
          { key: "recipient", label: "Who is it for?", type: "text", options: [], placeholder: "A friend, a parent, yourself" },
          { key: "occasion", label: "What is the occasion?", type: "text", options: [], placeholder: "A birthday, a quiet evening, no occasion" },
          { key: "tone", label: "Tone", type: "chips", options: ["Warm", "Quiet", "Playful", "Formal"] },
          { key: "takeaway", label: "What should it leave them with?", type: "textarea", options: [], placeholder: "One sentence is enough" },
        ],
        message: "I would like to write a poem from an idea.",
      },
      {
        id: "draft",
        label: "Bring a poem I wrote",
        promise: "Paste what you have. We will see how it sits, then shape it.",
        params: { entry_mode: "existing_draft" },
        fields: [{ key: "draft", label: "Your poem", type: "textarea", options: [], placeholder: "Paste the lines here" }],
        message: "I wrote a poem and would like help shaping it.",
      },
      {
        id: "form",
        label: "Pick a form first",
        promise: "Choose a shape, then we will write toward it.",
        params: { entry_mode: "new_idea" },
        fields: [{ key: "form_preset", label: "Form", type: "chips", options: ["Common meter", "Ballad", "Quatrain", "Free verse"] }],
        message: "I would like to pick a form first, then write the poem.",
      },
    ],
    deterministicTools: ["analyze_meter", "export_poem"],
    aiTools: ["set_poem_intent", "build_stanza_map", "propose_arc_edits", "apply_edit"],
    privacy: { localOnly: true, allowWeb: false, allowShell: false, excludeSleep: true, excludeGlobalMemory: true },
    estimatedContext: 8192,
    panel: { type: "builtin", component: "PoetryStudio", title: "Poetry Studio" },
    parameters: [
      { key: "entry_mode", label: "How are you starting?", type: "select", options: ["new_idea", "existing_draft"], default: "new_idea" },
      { key: "form_preset", label: "Default form", type: "select", options: ["common_meter", "ballad", "quatrain", "free_verse"], default: "common_meter" },
    ],
  },
];

export const SAMPLE_RUN: RecipeRun = {
  id: "run-preview",
  recipeId: "builtin.poetry-assistant",
  conversationId: "pc-poetry",
  title: "Poetry Assistant preview",
  mode: "preview",
  currentStage: "stanza_map",
  status: "in_progress",
  params: { entry_mode: "existing_draft", form_preset: "common_meter" },
  excludeSleep: true,
  excludeGlobalMemory: true,
  model: "ollama::qwen2.5:14b",
  createdAt: "2026-12-22T10:00:00Z",
  updatedAt: "2026-12-22T10:04:00Z",
  artifactCount: 3,
};

export const SAMPLE_RUN_VIEW: RecipeRunView = {
  run: SAMPLE_RUN,
  recipe: SAMPLE_RECIPES[0],
  stages: SAMPLE_STAGES,
  artifacts: [
    { id: "a1", runId: SAMPLE_RUN.id, stageId: "intent", artifactKey: "PoemIntent", payload: { recipient: "a friend", takeaway: "I kept the words I could not say" }, version: 1, updatedAt: SAMPLE_RUN.updatedAt },
    { id: "a2", runId: SAMPLE_RUN.id, stageId: "form", artifactKey: "PoemForm", payload: { preset: "common_meter", rhyme_scheme: "ABCB" }, version: 1, updatedAt: SAMPLE_RUN.updatedAt },
    { id: "a3", runId: SAMPLE_RUN.id, stageId: "stanza_map", artifactKey: "StanzaMap", payload: SAMPLE_MAP, version: 1, updatedAt: SAMPLE_RUN.updatedAt },
  ],
  revisions: [
    {
      id: "rev1",
      runId: SAMPLE_RUN.id,
      stageId: "arc_shaping",
      actionType: "reword_opening",
      rationale: "The second stanza can open on the cup, not the absence.",
      diff: {},
      snapshot: SAMPLE_MAP,
      createdAt: SAMPLE_RUN.updatedAt,
    },
  ],
  pendingEdit: { edits: [] },
};

export const SAMPLE_INTENT_RUN: RecipeRun = {
  ...SAMPLE_RUN,
  id: "run-intent",
  title: "Poem for a friend",
  mode: "full",
  currentStage: "intent",
  status: "in_progress",
  artifactCount: 0,
};

export const SAMPLE_INTENT_VIEW: RecipeRunView = {
  run: SAMPLE_INTENT_RUN,
  recipe: SAMPLE_RECIPES[0],
  stages: SAMPLE_STAGES,
  artifacts: [],
  revisions: [],
  pendingEdit: null,
};

export const SAMPLE_APPROVAL_EDITS = [
  {
    action: "reword_opening",
    target_stanza_index: 1,
    proposed_text: "A cup still waits beside the stair\nThe tea gone cold and still\nI learned the shape of missing there\nAnd named it as I will",
    rationale: "Open on the object, so the feeling arrives later.",
    meter_report: SAMPLE_METER_STAIR,
  },
  {
    action: "rewrite",
    target_stanza_index: 0,
    proposed_text: "The morning light across the bay\nStill holds the turning tide\nI kept the words I could not say\nAnd walked the quiet road beside",
    rationale: "Let the last line rest.",
    meter_report: SAMPLE_METER,
  },
  {
    action: "move",
    target_stanza_index: 1,
    move_to_index: 0,
    rationale: "Open on the stair, then the morning.",
  },
  {
    action: "cut",
    target_stanza_index: 1,
    rationale: "The second stanza repeats the first feeling.",
  },
];

export const SAMPLE_APPROVAL_RUN: RecipeRun = {
  ...SAMPLE_RUN,
  id: "run-approval",
  title: "Poem for a friend",
  mode: "full",
  currentStage: "arc_shaping",
  status: "waiting_approval",
  artifactCount: 4,
};

export const SAMPLE_APPROVAL_VIEW: RecipeRunView = {
  ...SAMPLE_RUN_VIEW,
  run: SAMPLE_APPROVAL_RUN,
  pendingEdit: { edits: SAMPLE_APPROVAL_EDITS },
};

export const SAMPLE_RESUME_RUN: RecipeRun = {
  ...SAMPLE_RUN,
  id: "run-resume",
  title: "Poem for a friend",
  mode: "full",
  currentStage: "stanza_map",
  status: "in_progress",
};

export const SAMPLE_RESUME_VIEW: RecipeRunView = {
  ...SAMPLE_RUN_VIEW,
  run: SAMPLE_RESUME_RUN,
  pendingEdit: { edits: [] },
};
