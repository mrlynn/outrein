import type { Message, SkillSettings } from "../api";
import type { SlashCommand } from "../components/Composer";

/** Skills for the preview and tests: one from the project, two from the library. */
export const SKILL_SETTINGS: SkillSettings = {
  enabled: true,
  libraryDir: "/Users/you/Library/Application Support/openharness/skills",
  skills: [
    {
      name: "review",
      description: "Review a change for bugs, with a file and line for each one",
      source: "workspace",
      dir: "/Users/you/code/app/.openharness/skills/review",
      files: ["checklist.md"],
      enabled: true,
    },
    {
      name: "release-notes",
      description: "Write release notes grouped by area from a list of merged changes",
      source: "library",
      dir: "/Users/you/Library/Application Support/openharness/skills/release-notes",
      files: [],
      enabled: true,
    },
    {
      name: "repro",
      description: "Turn a bug report into the smallest script that reproduces it",
      source: "library",
      dir: "/Users/you/Library/Application Support/openharness/skills/repro",
      files: ["template.sh"],
      enabled: false,
    },
  ],
};

export const SLASH_COMMANDS: SlashCommand[] = SKILL_SETTINGS.skills.filter((skill) => skill.enabled);

const base = { conversationId: "skill-1", createdAt: "2026-12-12T09:00:00Z", toolCallId: null, toolName: null, toolOk: null };

/** A chat where `/review` loaded the review skill before the model answered. */
export const SKILL_CHAT: Message[] = [
  { ...base, id: "k1", role: "user", content: "/review the CSV parser", model: null, toolCalls: null },
  {
    ...base,
    id: "k2",
    role: "assistant",
    content: "",
    model: "ollama::qwen2.5-coder:7b",
    toolCalls: [{ id: "skill_1", name: "load_skill", arguments: { name: "review" }, note: "Loaded by /review" }],
  },
  {
    ...base,
    id: "k3",
    role: "tool",
    content:
      "The user ran /review to load this skill for their message. Apply it to what the user wrote after the command: the CSV parser\n\n# Skill: review\n\nRead the change, then list each bug with a file and line. Check the checklist before you finish.\n\nOther files in this skill (read one with `load_skill` and `file`): checklist.md",
    model: null,
    toolCalls: null,
    toolCallId: "skill_1",
    toolName: "load_skill",
    toolOk: true,
  },
  {
    ...base,
    id: "k4",
    role: "assistant",
    content:
      "Two bugs in src/csv.rs:\n\n1. Line 41: a quoted field that ends the file is dropped, because the loop exits before the last push.\n2. Line 77: `\\r\\n` inside quotes splits the row.",
    model: "ollama::qwen2.5-coder:7b",
    toolCalls: null,
  },
];
