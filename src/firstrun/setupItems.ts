/** Optional extras after the first chat. Calm checklist, never a blocking step. */

export const SETUP_LATER_KEY = "outrein.setupLater";
export const FIRST_CHAT_KEY = "outrein.firstChat";

export type SetupId = "listen" | "cli" | "dream" | "import";

export interface SetupItem {
  id: SetupId;
  title: string;
  line: string;
}

export const SETUP_ITEMS: SetupItem[] = [
  { id: "listen", title: "Pip in your meetings", line: "Write down who says what, on this Mac." },
  { id: "cli", title: "Install the command line tool", line: "Run outrein in Terminal." },
  { id: "dream", title: "Turn on dreaming", line: "Let Outrein look over the day while you sleep." },
  { id: "import", title: "Import from ChatGPT or Claude", line: "Bring your old chats onto this Mac." },
];

export function setupLaterHidden(): boolean {
  try {
    return localStorage.getItem(SETUP_LATER_KEY) === "done";
  } catch {
    return false;
  }
}

export function hideSetupLater() {
  try {
    localStorage.setItem(SETUP_LATER_KEY, "done");
  } catch {
    // Without storage the checklist comes back next launch.
  }
}

export function markFirstChat() {
  try {
    localStorage.setItem(FIRST_CHAT_KEY, "1");
  } catch {
    // The starters still show for this session if the caller keeps them.
  }
}

export function wantsFirstChat(): boolean {
  try {
    return localStorage.getItem(FIRST_CHAT_KEY) === "1";
  } catch {
    return false;
  }
}

export function clearFirstChat() {
  try {
    localStorage.removeItem(FIRST_CHAT_KEY);
  } catch {
    // Fine.
  }
}
