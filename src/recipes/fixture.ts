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
    aiTools: ["set_poem_intent", "set_poem_form", "build_stanza_map", "propose_arc_edits", "apply_edit"],
    privacy: { localOnly: true, allowWeb: false, allowShell: false, excludeSleep: true, excludeGlobalMemory: true },
    estimatedContext: 8192,
    panel: { type: "builtin", component: "PoetryStudio", title: "Poetry Studio" },
    parameters: [
      { key: "entry_mode", label: "How are you starting?", type: "select", options: ["new_idea", "existing_draft"], default: "new_idea" },
      { key: "form_preset", label: "Default form", type: "select", options: ["common_meter", "ballad", "quatrain", "free_verse"], default: "common_meter" },
    ],
  },
  sampleRecipe({
    id: "builtin.meeting-notes",
    name: "Meeting notes to action items",
    icon: "notes",
    summary: "Turn a messy meeting into decisions and next steps.",
    duration: "A short sitting",
    outcome: "A clear recap: what was decided, what is still open, and who does what.",
    description: "Paste notes or talk through a meeting. Leave with decisions, open questions, and action items you can send.",
    stages: [
      { id: "gather", label: "Gather", summary: "Collect what was said, without filling gaps with guesses.", needs: "Paste the notes, or tell me what you remember. Rough is fine." },
      { id: "sort", label: "Sort", summary: "Separate decisions, open questions, and work that still needs an owner.", needs: "Check the three lists. Tell me what I sorted wrong." },
      { id: "owners", label: "Owners", summary: "Name who does what, and leave a blank where the notes never said.", needs: "Confirm each owner, or leave it blank if the meeting never named one." },
      { id: "recap", label: "Recap", summary: "Read the recap once more, then keep it when it is ready to send.", needs: "Read the recap. Approve this stage when you could send it as it stands.", approvalGate: true },
    ],
    starters: [
      { id: "paste", label: "Paste the notes", promise: "Drop in whatever you captured. Rough is fine.", params: {}, fields: [{ key: "notes", label: "Meeting notes", type: "textarea", options: [], placeholder: "Paste the notes, transcript, or scribbles" }], message: "I have notes from a meeting and want a clear recap with action items." },
      { id: "talk", label: "Talk through the meeting", promise: "No notes handy. We will reconstruct it together.", params: {}, fields: [], message: "I want to reconstruct a meeting from memory and leave with action items." },
      { id: "bullets", label: "I only have a few bullets", promise: "Start from a short list. We will fill the gaps without inventing facts.", params: {}, fields: [], message: "I only have a few bullets from a meeting. Help me turn them into a recap." },
    ],
  }),
  sampleRecipe({
    id: "builtin.learn-topic",
    name: "Learn a topic step by step",
    icon: "learn",
    summary: "Learn something properly, one sitting at a time.",
    duration: "A few sittings",
    outcome: "A plain map of the topic, practice you actually tried, and a note of what still feels fuzzy.",
    description: "Pick a topic, map it in ordinary language, practice, then check what stuck.",
    stages: [
      { id: "aim", label: "Aim", summary: "Name the topic, why it matters, and what useful would look like.", needs: "Tell me the topic, and what you want to be able to do with it." },
      { id: "map", label: "Map", summary: "Lay out the topic in ordinary language, in an order you can follow.", needs: "Read the map. Say which part to linger on, and which part to skip." },
      { id: "practice", label: "Practice", summary: "Try a few questions or a small exercise, then correct gently.", needs: "Answer in your own words. A rough try is more useful than a perfect one." },
      { id: "check", label: "Check", summary: "Recap what stuck, name what is still fuzzy, and keep a note for next time.", needs: "Read the recap. Approve this stage when it matches what you actually know.", approvalGate: true },
    ],
    starters: [
      { id: "topic", label: "I have a topic", promise: "Name it, and say why it matters to you.", params: {}, fields: [], message: "I want to learn a topic step by step." },
      { id: "start", label: "Help me pick a starting point", promise: "You know the area, not the first question.", params: {}, fields: [], message: "I know the area I want to learn, but not where to start." },
      { id: "deeper", label: "I already know a little", promise: "Skip the basics that are already solid. Go to the next layer.", params: {}, fields: [], message: "I already know a little about this topic and want the next layer." },
    ],
  }),
  sampleRecipe({
    id: "builtin.code-review",
    name: "Careful code review",
    icon: "review",
    summary: "Read a folder closely and leave with a review you can use.",
    duration: "About an hour",
    outcome: "A written review: what looks solid, what to fix, and what is only a suggestion.",
    description: "Choose a folder. The assistant may read and search files there. It cannot edit, run a shell, or leave this Mac.",
    needsFolder: true,
    stages: [
      { id: "scope", label: "Scope", summary: "Agree what to read, and what this review is for.", needs: "Say what this review is for. The folder is already chosen." },
      { id: "read", label: "Read", summary: "Read the code in the chosen folder. Nothing is edited.", needs: "I am reading the folder. Point me at a file if I should start there." },
      { id: "findings", label: "Findings", summary: "Sort what matters: fix soon, consider, or leave as a note.", needs: "Read the findings. Tell me what is overstated, and what I missed." },
      { id: "report", label: "Report", summary: "Write the review, then keep it when you could share it.", needs: "Read the report. Approve this stage when you could share it as it stands.", approvalGate: true },
    ],
    starters: [
      { id: "folder", label: "Review this folder", promise: "A careful pass over the code you point at.", params: {}, fields: [], message: "I would like a careful review of the folder I chose." },
      { id: "change", label: "Look at a recent change", promise: "Name the files or the change. We will read those first.", params: {}, fields: [], message: "I would like a review of a recent change in the folder I chose." },
      { id: "concern", label: "Focus on one concern", promise: "Clarity, tests, safety, or another worry you name.", params: {}, fields: [], message: "I would like a code review focused on one concern." },
    ],
  }),
  sampleRecipe({
    id: "builtin.letter-drafter",
    name: "Letter or email drafter",
    icon: "letter",
    summary: "Draft a letter or email in your own voice.",
    duration: "A short sitting",
    outcome: "A letter or email you can send, after you have read it once more.",
    description: "Name who it is for and what it must say. Shape the tone, draft, then read it through before you keep it.",
    stages: [
      { id: "purpose", label: "Purpose", summary: "Name who it is for, what it must say, and what it must not say.", needs: "Tell me who this is for, and the one thing it must accomplish." },
      { id: "shape", label: "Shape", summary: "Agree the tone and the order of the points before any full draft.", needs: "Check the outline. Move a point, or change the tone, before we draft." },
      { id: "draft", label: "Draft", summary: "Write the letter in the person's voice, then take their edits.", needs: "Read the draft. Mark any line that does not sound like you." },
      { id: "readthrough", label: "Read-through", summary: "Read it once more, then keep it when you could send it.", needs: "Read the letter once more. Approve this stage when you could send it.", approvalGate: true },
    ],
    starters: [
      { id: "write", label: "Write a letter", promise: "Say who it is for and what it must accomplish.", params: {}, fields: [], message: "I would like to write a letter or email." },
      { id: "reply", label: "Reply to a message", promise: "Paste what you received. We will answer it without inventing facts.", params: {}, fields: [], message: "I need to reply to a message." },
      { id: "revise", label: "Revise a draft I have", promise: "Paste the draft. We will keep your voice and tighten the rest.", params: {}, fields: [], message: "I have a draft I would like to revise." },
    ],
  }),
];

function sampleRecipe(partial: {
  id: string;
  name: string;
  icon: string;
  summary: string;
  duration: string;
  outcome: string;
  description: string;
  needsFolder?: boolean;
  stages: { id: string; label: string; summary: string; needs: string; approvalGate?: boolean }[];
  starters: RecipeInfo["starters"];
}): RecipeInfo {
  return {
    id: partial.id,
    name: partial.name,
    version: "1.0.0",
    author: "Outrein",
    category: "starter",
    starter: true,
    description: partial.description,
    summary: partial.summary,
    duration: partial.duration,
    icon: partial.icon,
    outcome: partial.outcome,
    source: "builtin",
    stageCount: partial.stages.length,
    stages: partial.stages.map((stage) => ({
      id: stage.id,
      label: stage.label,
      summary: stage.summary,
      needs: stage.needs,
      action: { label: "Continue", kind: "focus" },
      chips: [],
      skill: stage.id,
      inputArtifacts: [],
      outputArtifact: stage.id,
      approvalGate: !!stage.approvalGate,
      previewSupported: false,
    })),
    starters: partial.starters,
    deterministicTools: [],
    aiTools: [],
    privacy: { localOnly: true, allowWeb: false, allowShell: false, excludeSleep: true, excludeGlobalMemory: true },
    estimatedContext: 8192,
    panel: null,
    parameters: [],
    needsFolder: partial.needsFolder,
  };
}

export const SAMPLE_MEETING = SAMPLE_RECIPES[1];

export const SAMPLE_COPY: RecipeInfo = {
  ...SAMPLE_MEETING,
  id: "user.meeting-notes-to-action-items-copy",
  name: "Meeting notes to action items copy",
  starter: false,
  source: "user",
  folderPath: "/tmp/outrein-recipes/user.meeting-notes-to-action-items-copy",
};

export const SAMPLE_BROKEN: RecipeInfo = {
  ...SAMPLE_MEETING,
  id: "user.broken-notes",
  name: "broken-notes",
  source: "user",
  starter: false,
  problem: "This recipe's recipe.json could not be read. Open the folder and check the file.",
  summary: "This copy could not be loaded.",
};

export const SAMPLE_GALLERY_RECIPES: RecipeInfo[] = [...SAMPLE_RECIPES, SAMPLE_COPY, SAMPLE_BROKEN];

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

function starterRunView(recipe: RecipeInfo, title: string, stage: string, conversationId: string): RecipeRunView {
  return {
    run: {
      ...SAMPLE_RUN,
      id: `run-${recipe.id}`,
      recipeId: recipe.id,
      conversationId,
      title,
      mode: "full",
      currentStage: stage,
      status: "in_progress",
    },
    recipe,
    stages: recipe.stages ?? [],
    artifacts: [],
    revisions: [],
    pendingEdit: { edits: [] },
  };
}

export const SAMPLE_LEARN_VIEW: RecipeRunView = {
  ...starterRunView(SAMPLE_RECIPES[2], "Learning local LLM open-weight models", "practice", "learn-run"),
  artifacts: [
    {
      id: "learn-aim",
      runId: "run-builtin.learn-topic",
      stageId: "aim",
      artifactKey: "LearningAim",
      payload: { skipped: true, summary: "The person asked to go straight to the explanation." },
      version: 1,
      updatedAt: SAMPLE_RUN.updatedAt,
    },
    {
      id: "learn-map",
      runId: "run-builtin.learn-topic",
      stageId: "map",
      artifactKey: "TopicMap",
      payload: { skipped: true, summary: "The person asked to go straight to the explanation." },
      version: 1,
      updatedAt: SAMPLE_RUN.updatedAt,
    },
  ],
};
export const SAMPLE_MEETING_VIEW = starterRunView(SAMPLE_RECIPES[1], "Tuesday planning notes", "sort", "meeting-run");
export const SAMPLE_REVIEW_VIEW = starterRunView(SAMPLE_RECIPES[3], "Review of the notes folder", "findings", "review-run");
export const SAMPLE_LETTER_VIEW = starterRunView(SAMPLE_RECIPES[4], "Note to a neighbor", "draft", "letter-run");
