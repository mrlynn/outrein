import type { ChatMode } from "../components/ModeSwitch";
import type { Interest } from "./choices";

export interface Starter {
  title: string;
  prompt: string;
  mode: ChatMode;
  for: Interest[];
}

/** Four prompts that show what Outrein is for, on the first chat. */
export const FIRST_CHAT: Starter[] = [
  {
    title: "Write with me",
    prompt: "Help me write a short, friendly note to my team about moving our weekly meeting to Thursdays.",
    mode: "chat",
    for: ["writing"],
  },
  {
    title: "A simple recipe",
    prompt: "Give me a weeknight recipe for lemon pasta for two, with a short shopping list.",
    mode: "chat",
    for: ["planning"],
  },
  {
    title: "Listen to a call",
    prompt: "How do I listen to a call with Outrein, and what stays on this Mac?",
    mode: "chat",
    for: ["looking"],
  },
  {
    title: "Private by default",
    prompt: "What stays on this Mac when I chat, and what never leaves it?",
    mode: "chat",
    for: ["looking"],
  },
];

export const STARTERS: Starter[] = [
  ...FIRST_CHAT,
  { title: "Make a file", prompt: "Make a one-page HTML to-do list app with local storage, and save it as todo.html.", mode: "chat", for: ["code", "files"] },
  { title: "Explain something", prompt: "Explain how a hash map works, with a small example in Python.", mode: "chat", for: ["research", "code"] },
  { title: "Plan a change", prompt: "Look at the project in my workspace folder and propose a plan to add a README with setup steps.", mode: "plan", for: ["code", "files"] },
  { title: "Teach me a topic", prompt: "Teach me how tides work in five short steps, and check that I followed after each one.", mode: "chat", for: ["research"] },
  { title: "Plan my week", prompt: "Help me plan my week. Ask me what's on my plate, one question at a time, then lay it out day by day.", mode: "chat", for: ["planning"] },
  { title: "Sharpen a draft", prompt: "I'll paste a draft. Point out the three edits that would help it most, then show me the first one.", mode: "chat", for: ["writing"] },
  { title: "Tidy a folder", prompt: "List what's in my workspace folder, group the files by what they are, and suggest a tidier layout. Don't move anything yet.", mode: "chat", for: ["files"] },
];

/** Four starters, the ones that match what the person came for first. */
export function startersFor(interests: Interest[]): Starter[] {
  if (interests.length === 0) return FIRST_CHAT;
  const hits = (s: Starter) => s.for.filter((i) => interests.includes(i)).length;
  return [...STARTERS].sort((a, b) => hits(b) - hits(a)).slice(0, 4);
}
